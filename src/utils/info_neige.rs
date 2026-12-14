use lazy_static::lazy_static;
use regex::Regex;
use sqlx::PgPool;
use std::time::Duration;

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

lazy_static! {
    static ref LINE_RE: Regex = Regex::new(
        r#"<line\s+id="([0-9]+)"\s+geom="([^"]*)"\s+type="([0-9]+)"\s*/>"#
    )
    .expect("expression régulière valide pour genxml2.php");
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
}
