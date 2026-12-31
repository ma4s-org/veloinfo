use futures::stream::{self, StreamExt};
use lazy_static::lazy_static;
use regex::Regex;
use serde::Serialize;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// Carte Info Neige : https://www.infoneige.ca/vdm/
//
// `genxml2.php` renvoie tous les tronçons du réseau Géobase de l'île de
// Montréal avec leur état de chargement de la neige. Le service n'est pas une
// API officielle : il est utilisé par la carte d'infoneige.ca et peut changer
// sans préavis. Les données sous-jacentes viennent des données ouvertes de la
// Ville de Montréal (CC BY 4.0).
const GENXML_URL: &str = "https://www.infoneige.ca/vdm/genxml2.php?minlat=45.38&maxlat=45.73&minlng=-74.05&maxlng=-73.42&u=";

// Une réponse contenant moins de tronçons que ce seuil est considérée comme
// invalide : on conserve alors l'import précédent plutôt que de vider la
// couche. Le réseau complet compte environ 35 000 tronçons.
const MIN_SEGMENTS: usize = 1_000;

// Taille des lots d'insertion : quatre tableaux d'environ 4 000 valeurs
// restent bien en dessous des limites de PostgreSQL.
const INSERT_CHUNK: usize = 4_000;

// Détails d'un tronçon (côtés, état et date de ramassage). Cette page est
// interrogée à la demande quand un tronçon est cliqué, puis mise en cache.
const POLYLINE_INFO_URL: &str = "https://www.infoneige.ca/vdm/polylineInfo.php?u=&id=";
const DETAILS_TTL: Duration = Duration::from_secs(300);
const DETAILS_ERROR_TTL: Duration = Duration::from_secs(60);
const DETAILS_CONCURRENCY: usize = 8;

lazy_static! {
    static ref LINE_RE: Regex = Regex::new(
        r#"<line\s+id="([0-9]+)"\s+geom="([^"]*)"\s+type="([0-9]+)"\s*/>"#
    )
    .expect("expression régulière valide pour genxml2.php");
    static ref COMMENT_RE: Regex = Regex::new(r"(?s)<!--.*?-->")
        .expect("expression régulière valide pour les commentaires HTML");
    static ref HEADER_RE: Regex = Regex::new(r"(?is)<td[^>]*>\s*<strong>(.*?)</strong>(.*?)</td>")
        .expect("expression régulière valide pour l'en-tête Info Neige");
    static ref BR_RE: Regex = Regex::new(r"(?i)<br\s*/?>")
        .expect("expression régulière valide pour les sauts de ligne");
    static ref SIDE_RE: Regex = Regex::new(r"(?is)<u>\s*(CÔTÉ[^<]*)</u>")
        .expect("expression régulière valide pour les côtés Info Neige");
    static ref STATUS_RE: Regex = Regex::new(r"(?is)<strong>(.*?)</strong>")
        .expect("expression régulière valide pour le statut Info Neige");
    static ref SCHEDULE_RE: Regex =
        Regex::new(r#"(?is)<td[^>]*text-align:\s*center;[^>]*>(.*?)</td>"#)
            .expect("expression régulière valide pour l'horaire Info Neige");
    static ref TAG_RE: Regex = Regex::new(r"(?s)<[^>]*>")
        .expect("expression régulière valide pour les balises HTML");
    static ref NUM_ENTITY_RE: Regex = Regex::new(r"&#(\d+);")
        .expect("expression régulière valide pour les entités numériques");
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InfoNeigeSide {
    pub side: String,
    pub status: String,
    pub schedule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InfoNeigeDetails {
    pub street: Option<String>,
    pub between: Option<String>,
    pub sides: Vec<InfoNeigeSide>,
}

struct CachedDetails {
    fetched_at: Instant,
    details: Option<InfoNeigeDetails>,
}

impl CachedDetails {
    fn is_fresh(&self, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.fetched_at);
        if self.details.is_some() {
            age < DETAILS_TTL
        } else {
            age < DETAILS_ERROR_TTL
        }
    }
}

static DETAILS_CACHE: OnceLock<Mutex<HashMap<i64, CachedDetails>>> = OnceLock::new();
static INFO_NEIGE_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn details_cache() -> &'static Mutex<HashMap<i64, CachedDetails>> {
    DETAILS_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn info_neige_client() -> &'static reqwest::Client {
    INFO_NEIGE_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("veloinfo (+https://veloinfo.quebec)")
            .build()
            .expect("client HTTP Info Neige")
    })
}

fn decode_entities(input: &str) -> String {
    let with_numeric = NUM_ENTITY_RE.replace_all(input, |captures: &regex::Captures| {
        captures
            .get(1)
            .and_then(|value| value.as_str().parse::<u32>().ok())
            .and_then(char::from_u32)
            .map(|character| character.to_string())
            .unwrap_or_default()
    });
    with_numeric
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn html_to_text(raw: &str) -> String {
    let stripped = TAG_RE.replace_all(raw, " ");
    let decoded = decode_entities(&stripped)
        .replace('\u{a0}', " ")
        .replace('\u{2011}', "-");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_header(html: &str) -> (Option<String>, Option<String>) {
    let Some(captures) = HEADER_RE.captures(html) else {
        return (None, None);
    };

    let street = captures
        .get(1)
        .map(|value| html_to_text(value.as_str()))
        .filter(|value| !value.is_empty());

    let between = captures
        .get(2)
        .map(|value| {
            BR_RE
                .split(value.as_str())
                .map(html_to_text)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|value| !value.is_empty());

    (street, between)
}

/// Extrait le nom de la rue, le tronçon et, pour chaque côté, l'état et
/// l'horaire de ramassage de la page `polylineInfo.php`.
pub fn parse_polyline_info(raw: &str) -> Option<InfoNeigeDetails> {
    let cleaned = COMMENT_RE.replace_all(raw, " ");
    let html = cleaned.as_ref();
    let (street, between) = parse_header(html);

    let sides = SIDE_RE
        .captures_iter(html)
        .filter_map(|captures| {
            let full = captures.get(0)?;
            let side = html_to_text(captures.get(1)?.as_str());
            let rest = &html[full.end()..];
            let end = SIDE_RE
                .find(rest)
                .map(|next| next.start())
                .unwrap_or(rest.len());
            let chunk = &rest[..end];

            let status = STATUS_RE
                .captures(chunk)
                .map(|captures| html_to_text(captures.get(1).unwrap().as_str()))
                .unwrap_or_default();
            if status.is_empty() {
                return None;
            }

            let schedule = SCHEDULE_RE
                .captures(chunk)
                .map(|captures| html_to_text(captures.get(1).unwrap().as_str()))
                .filter(|value| !value.is_empty());

            Some(InfoNeigeSide {
                side,
                status,
                schedule,
            })
        })
        .collect::<Vec<_>>();

    if street.is_none() && sides.is_empty() {
        return None;
    }

    Some(InfoNeigeDetails {
        street,
        between,
        sides,
    })
}

async fn fetch_polyline_info(client: &reqwest::Client, id: i64) -> Option<InfoNeigeDetails> {
    let url = format!("{POLYLINE_INFO_URL}{id}&w=400");
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    parse_polyline_info(&body)
}

/// Récupère les détails Info Neige des tronçons montréalais demandés, avec un
/// cache en mémoire et des requêtes limitées en parallèle.
pub async fn fetch_info_neige_details(ids: &[i64]) -> HashMap<i64, InfoNeigeDetails> {
    let mut unique: Vec<i64> = Vec::new();
    for id in ids {
        if !unique.contains(id) {
            unique.push(*id);
        }
    }

    let now = Instant::now();
    let mut result = HashMap::new();
    let mut missing = Vec::new();

    {
        let cache = details_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for id in unique {
            match cache.get(&id) {
                Some(entry) if entry.is_fresh(now) => {
                    if let Some(details) = &entry.details {
                        result.insert(id, details.clone());
                    }
                }
                _ => missing.push(id),
            }
        }
    }

    if missing.is_empty() {
        return result;
    }

    let client = info_neige_client();
    let fetched = stream::iter(missing)
        .map(move |id| async move { (id, fetch_polyline_info(client, id).await) })
        .buffer_unordered(DETAILS_CONCURRENCY)
        .collect::<Vec<_>>()
        .await;

    let now = Instant::now();
    let mut cache = details_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.retain(|_, entry| entry.is_fresh(now));
    for (id, details) in fetched {
        if let Some(details) = &details {
            result.insert(id, details.clone());
        }
        cache.insert(
            id,
            CachedDetails {
                fetched_at: now,
                details,
            },
        );
    }

    result
}

#[derive(Debug, PartialEq)]
struct SnowLine {
    id: i64,
    code: i16,
    wkt: String,
}

/// Convertit la géométrie `lng,lat;lng,lat;…` de genxml2.php en WKT.
///
/// Les points consécutifs identiques sont ignorés : une ligne composée d'un
/// seul point répété serait refusée par PostGIS.
fn geom_to_wkt(raw: &str) -> Option<String> {
    let mut points: Vec<(f64, f64)> = Vec::new();

    for pair in raw.split(';') {
        let mut parts = pair.split(',');
        let lng: f64 = parts.next()?.trim().parse().ok()?;
        let lat: f64 = parts.next()?.trim().parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        if !lng.is_finite() || !lat.is_finite() {
            return None;
        }
        if !(-180.0..=180.0).contains(&lng) || !(-90.0..=90.0).contains(&lat) {
            return None;
        }
        if points.last() == Some(&(lng, lat)) {
            continue;
        }
        points.push((lng, lat));
    }

    if points.len() < 2 {
        return None;
    }

    let body = points
        .iter()
        .map(|(lng, lat)| format!("{lng} {lat}"))
        .collect::<Vec<_>>()
        .join(", ");

    Some(format!("LINESTRING({body})"))
}

/// Extrait les tronçons du XML renvoyé par genxml2.php.
fn parse_lines(xml: &str) -> Vec<SnowLine> {
    LINE_RE
        .captures_iter(xml)
        .filter_map(|captures| {
            let id = captures.get(1)?.as_str().parse::<i64>().ok()?;
            let code = captures.get(3)?.as_str().parse::<i16>().ok()?;
            let wkt = geom_to_wkt(captures.get(2)?.as_str())?;
            Some(SnowLine { id, code, wkt })
        })
        .collect()
}

/// Remplace tous les tronçons dans une seule transaction : les lecteurs
/// voient soit l'ancien import, soit le nouveau.
async fn replace_snow_removal(conn: &PgPool, lines: &[SnowLine]) -> Result<(), sqlx::Error> {
    let mut tx = conn.begin().await?;

    // Seuls les tronçons de Montréal sont remplacés : les données de Québec
    // (voir `quebec_snow`) sont importées séparément et doivent être
    // conservées.
    sqlx::query("DELETE FROM snow_removal WHERE city = 'montreal'")
        .execute(&mut *tx)
        .await?;

    for chunk in lines.chunks(INSERT_CHUNK) {
        let ids: Vec<i64> = chunk.iter().map(|line| line.id).collect();
        let codes: Vec<i16> = chunk.iter().map(|line| line.code).collect();
        let wkts: Vec<&str> = chunk.iter().map(|line| line.wkt.as_str()).collect();

        sqlx::query(
            r#"
            INSERT INTO snow_removal (id, city, kind, code, geom)
            SELECT id, 'montreal', 'street', code,
                   ST_Transform(ST_GeomFromText(wkt, 4326), 3857)
            FROM unnest($1::bigint[], $2::smallint[], $3::text[]) AS t(id, code, wkt)
            "#,
        )
        .bind(ids)
        .bind(codes)
        .bind(wkts)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// Télécharge l'état du chargement de la neige de l'île de Montréal et
/// remplace l'import précédent.
///
/// En cas d'échec réseau, de réponse inattendue ou de géométries illisibles,
/// les données déjà en base sont conservées : la couche reste affichable avec
/// le dernier état connu.
pub async fn fetch_info_neige_data(conn: &PgPool) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("veloinfo (+https://veloinfo.quebec)")
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Error building Info Neige http client: {}", error);
            return;
        }
    };

    let response = match client.get(GENXML_URL).send().await {
        Ok(response) => response,
        Err(error) => {
            eprintln!("Error fetching Info Neige data: {}", error);
            return;
        }
    };

    if !response.status().is_success() {
        eprintln!(
            "Info Neige request failed with status {}",
            response.status()
        );
        return;
    }

    let body = match response.text().await {
        Ok(body) => body,
        Err(error) => {
            eprintln!("Error reading Info Neige response: {}", error);
            return;
        }
    };

    let lines = parse_lines(&body);
    if lines.len() < MIN_SEGMENTS {
        eprintln!(
            "Unexpected Info Neige response ({} street segments); keeping previous import",
            lines.len()
        );
        return;
    }

    match replace_snow_removal(conn, &lines).await {
        Ok(()) => println!(
            "Done fetching Info Neige data ({} street segments)",
            lines.len()
        ),
        Err(error) => eprintln!("Error replacing Info Neige data: {}", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convertit_une_geometrie_en_wkt() {
        let wkt = geom_to_wkt("-73.569727,45.519411;-73.571547,45.520238").unwrap();
        assert_eq!(
            wkt,
            "LINESTRING(-73.569727 45.519411, -73.571547 45.520238)"
        );
    }

    #[test]
    fn ignore_les_points_consecutifs_identiques() {
        let wkt = geom_to_wkt("-73.5,45.5;-73.5,45.5;-73.6,45.6").unwrap();
        assert_eq!(wkt, "LINESTRING(-73.5 45.5, -73.6 45.6)");
    }

    #[test]
    fn refuse_les_geometries_invalides() {
        assert!(geom_to_wkt("").is_none());
        assert!(geom_to_wkt("-73.5,45.5").is_none());
        assert!(geom_to_wkt("-73.5,45.5;200,45.6").is_none());
        assert!(geom_to_wkt("-73.5,45.5;-73.6").is_none());
        assert!(geom_to_wkt("-73.5,45.5;-73.5,45.5").is_none());
    }

    #[test]
    fn lit_le_xml_de_genxml2() {
        let xml = r#"<lines>
            <line id="1220012" geom="-73.569727,45.519411;-73.571547,45.520238" type="0" />
            <line id="1220013" geom="-73.571655,45.520247;-73.571729,45.520294" type="7" />
        </lines>"#;

        let lines = parse_lines(xml);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].id, 1_220_012);
        assert_eq!(lines[0].code, 0);
        assert_eq!(lines[1].code, 7);
        assert!(lines[0].wkt.starts_with("LINESTRING("));
    }

    #[test]
    fn ignore_les_lignes_sans_geometrie_valide() {
        let xml = r#"<lines>
            <line id="1" geom="" type="0" />
            <line id="2" geom="-73.5,45.5;-73.6,45.6" type="0" />
        </lines>"#;

        let lines = parse_lines(xml);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].id, 2);
    }

    #[test]
    fn lit_les_details_d_un_troncon_infoneige() {
        let html = r#"<div style="width:180px">
            <table>
            <tr><td align=center>
            <strong>avenue des Pins Est</strong><br>
            entre rue Drolet<br>et rue Saint-Denis<br>
            </td></tr>
            <tr><td align=center>
              <u>CÔTÉ  SUD :</u><br>
            </td></tr>
            <tr><td align=center style="background-color:#FFFF00;">
              <strong>Ramassage planifié</strong><br>
              <!-- <a href=cote.php?u=&cote=12502421>Connaître les détails</a> -->
            </td></tr>
            <tr><td style="background-color:#FFFF00; text-align:center; padding-bottom:4px;">
              le 2&nbsp;janvier 19h<br>
            </td></tr>
            <tr><td align=center>
              <u>CÔTÉ  NORD IMPAIR (365&#8209;371):</u><br>
            </td></tr>
            <tr><td align=center style="background-color:#FFFF00;">
              <strong>Ramassage planifié</strong>
            </td></tr>
            <tr><td style="background-color:#FFFF00; text-align:center; padding-bottom:4px;">
              le 2&nbsp;janvier 7h<br>
            </td></tr>
            </table></div>"#;

        let details = parse_polyline_info(html).unwrap();
        assert_eq!(details.street.as_deref(), Some("avenue des Pins Est"));
        assert_eq!(
            details.between.as_deref(),
            Some("entre rue Drolet et rue Saint-Denis")
        );
        assert_eq!(
            details.sides,
            vec![
                InfoNeigeSide {
                    side: "CÔTÉ SUD :".to_string(),
                    status: "Ramassage planifié".to_string(),
                    schedule: Some("le 2 janvier 19h".to_string()),
                },
                InfoNeigeSide {
                    side: "CÔTÉ NORD IMPAIR (365-371):".to_string(),
                    status: "Ramassage planifié".to_string(),
                    schedule: Some("le 2 janvier 7h".to_string()),
                },
            ]
        );
    }

    #[test]
    fn gere_un_troncon_sans_horaire() {
        let html = r#"<table>
            <tr><td align=center><strong>rue Berri</strong><br>
            entre rue Roy Est<br>et avenue Duluth Est<br></td></tr>
            <tr><td align=center><u>CÔTÉ  EST IMPAIR :</u><br></td></tr>
            <tr><td align=center style="background-color:#00CCCC;">
              <strong>Ramassage non planifié</strong>
            </td></tr>
            <tr><td style="background-color:#00CCCC; text-align:center; padding-bottom:4px;">
            </td></tr>
        </table>"#;

        let details = parse_polyline_info(html).unwrap();
        assert_eq!(details.sides.len(), 1);
        assert_eq!(details.sides[0].side, "CÔTÉ EST IMPAIR :");
        assert_eq!(details.sides[0].status, "Ramassage non planifié");
        assert_eq!(details.sides[0].schedule, None);
    }

    #[test]
    fn refuse_une_page_sans_details() {
        assert!(parse_polyline_info("<html><body>Erreur</body></html>").is_none());
    }
}
