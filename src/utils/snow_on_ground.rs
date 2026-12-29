use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use reqwest::Client;
use serde::Deserialize;
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use std::time::Duration;

use crate::db::edge::Edge;

// Analyse de neige au sol du Service météorologique du Canada :
// CaLDAS-NSRPS (système d'assimilation de surface, grille HRDPS 2,5 km),
// publiée toutes les 3 heures dans GeoMet (WCS, données ouvertes).
const WCS_URL: &str = "https://geo.weather.gc.ca/geomet";
const CALDAS_COVERAGE: &str = "CaLDAS-NSRPS_2.5km_SnowDepth";

// Observations ponctuelles des stations météorologiques ECCC (SWOB). On
// importe le Québec élargi pour couvrir les points affichés sur la carte.
const SWOB_API_URL: &str = "https://api.weather.gc.ca/collections/swob-realtime/items";
const SWOB_BBOX: &str = "-80.0,44.0,-57.0,63.0";
const SWOB_PROPERTIES: &str =
    "date_tm-value,stn_nam-value,tc_id-value,snw_dpth,snw_dpth-uom,snw_dpth-qa";
const SWOB_WINDOW_MINUTES: i64 = 60;
const SWOB_PAGE_SIZE: usize = 10_000;
const SWOB_MAX_PAGES: usize = 10;
const SWOB_SOURCE: &str = "eccc-swob";

const BBOX_MARGIN_DEG: f64 = 0.05;

// Seuil : moins de 1 cm de neige n'est pas considéré comme de la neige au
// sol.
pub const MIN_SNOW_DEPTH_CM: f64 = 1.0;

#[derive(Debug, Clone, PartialEq, FromRow)]
struct CityPoint {
    name: String,
    lon: f64,
    lat: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct StationObservation {
    station_id: String,
    station_name: String,
    lon: f64,
    lat: f64,
    depth_cm: f64,
    measured_at: DateTime<Utc>,
    qa: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct SwobResponse {
    #[serde(default)]
    features: Vec<SwobFeature>,
    #[serde(rename = "numberMatched", default)]
    number_matched: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct SwobFeature {
    #[serde(default)]
    geometry: Option<SwobGeometry>,
    #[serde(default)]
    properties: SwobProperties,
}

#[derive(Debug, Deserialize)]
struct SwobGeometry {
    #[serde(default)]
    coordinates: Vec<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct SwobProperties {
    #[serde(rename = "date_tm-value", default)]
    date_tm: Option<String>,
    #[serde(rename = "stn_nam-value", default)]
    station_name: Option<String>,
    #[serde(rename = "tc_id-value", default)]
    station_id: Option<String>,
    #[serde(rename = "snw_dpth", default)]
    snow_depth: Option<f64>,
    #[serde(rename = "snw_dpth-uom", default)]
    snow_depth_uom: Option<String>,
    #[serde(rename = "snw_dpth-qa", default)]
    snow_depth_qa: Option<i32>,
}

fn snow_depth_to_cm(raw: f64, uom: Option<&str>) -> Option<f64> {
    if !raw.is_finite() {
        return None;
    }
    let factor = match uom.map(str::trim).map(str::to_lowercase).as_deref() {
        None | Some("cm") => 1.0,
        Some("mm") => 0.1,
        Some("m") => 100.0,
        Some(_) => return None,
    };
    let depth_cm = raw * factor;
    // Les valeurs négatives (souvent -1) signalent une mesure absente.
    (depth_cm >= 0.0).then_some(depth_cm)
}

fn parse_swob_features(features: &[SwobFeature]) -> Vec<StationObservation> {
    let mut latest: HashMap<String, StationObservation> = HashMap::new();

    for feature in features {
        let properties = &feature.properties;
        let Some(raw_date) = properties.date_tm.as_deref() else {
            continue;
        };
        let Ok(measured_at) = DateTime::parse_from_rfc3339(raw_date) else {
            continue;
        };
        let measured_at = measured_at.with_timezone(&Utc);

        let Some(station_name) = properties
            .station_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            continue;
        };

        let Some(depth_cm) =
            properties
                .snow_depth
                .and_then(|depth| snow_depth_to_cm(depth, properties.snow_depth_uom.as_deref()))
        else {
            continue;
        };

        let Some(geometry) = feature.geometry.as_ref() else {
            continue;
        };
        let (Some(lon), Some(lat)) = (
            geometry.coordinates.first().copied(),
            geometry.coordinates.get(1).copied(),
        ) else {
            continue;
        };
        if !lon.is_finite() || !lat.is_finite() || !(-180.0..=180.0).contains(&lon) || !(-90.0..=90.0).contains(&lat) {
            continue;
        }

        let station_id = properties
            .station_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .unwrap_or(station_name)
            .to_string();
        let observation = StationObservation {
            station_id: station_id.clone(),
            station_name: station_name.to_string(),
            lon,
            lat,
            depth_cm,
            measured_at,
            qa: properties.snow_depth_qa,
        };

        let replace = latest
            .get(&station_id)
            .map(|previous| {
                observation.measured_at > previous.measured_at
                    || (observation.measured_at == previous.measured_at
                        && observation.qa.unwrap_or(-1) > previous.qa.unwrap_or(-1))
            })
            .unwrap_or(true);
        if replace {
            latest.insert(station_id, observation);
        }
    }

    latest.into_values().collect()
}

async fn fetch_swob_page(
    client: &Client,
    start: DateTime<Utc>,
    offset: usize,
) -> Result<SwobResponse, String> {
    let mut url = reqwest::Url::parse(SWOB_API_URL).map_err(|error| format!("URL SWOB : {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("f", "json");
        query.append_pair("bbox", SWOB_BBOX);
        query.append_pair(
            "datetime",
            &format!(
                "{}/..",
                start.to_rfc3339_opts(SecondsFormat::Secs, true)
            ),
        );
        query.append_pair("limit", &SWOB_PAGE_SIZE.to_string());
        query.append_pair("offset", &offset.to_string());
        query.append_pair("properties", SWOB_PROPERTIES);
    }

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("requête SWOB : {error}"))?;
    if !response.status().is_success() {
        return Err(format!("statut HTTP SWOB : {}", response.status()));
    }
    response
        .json::<SwobResponse>()
        .await
        .map_err(|error| format!("lecture réponse SWOB : {error}"))
}

async fn update_snow_observations(
    conn: &PgPool,
    observations: &[StationObservation],
) -> Result<u64, sqlx::Error> {
    let sources: Vec<&str> = vec![SWOB_SOURCE; observations.len()];
    let station_ids: Vec<&str> = observations
        .iter()
        .map(|observation| observation.station_id.as_str())
        .collect();
    let station_names: Vec<&str> = observations
        .iter()
        .map(|observation| observation.station_name.as_str())
        .collect();
    let lons: Vec<f64> = observations.iter().map(|observation| observation.lon).collect();
    let lats: Vec<f64> = observations.iter().map(|observation| observation.lat).collect();
    let depths: Vec<f64> = observations
        .iter()
        .map(|observation| observation.depth_cm)
        .collect();
    let measured_ats: Vec<DateTime<Utc>> = observations
        .iter()
        .map(|observation| observation.measured_at)
        .collect();
    let qas: Vec<Option<i32>> = observations.iter().map(|observation| observation.qa).collect();

    let updated: (i64,) = sqlx::query_as(
        r#"
        WITH input(source, station_id, station_name, lon, lat, depth_cm, measured_at, qa) AS (
            SELECT * FROM unnest(
                $1::text[],
                $2::text[],
                $3::text[],
                $4::float8[],
                $5::float8[],
                $6::float8[],
                $7::timestamptz[],
                $8::int[]
            )
        ),
        upserted AS (
            INSERT INTO snow_observation (
                source,
                station_id,
                station_name,
                geom,
                depth_cm,
                measured_at,
                qa,
                imported_at
            )
            SELECT
                source,
                station_id,
                station_name,
                ST_SetSRID(ST_MakePoint(lon, lat), 4326),
                depth_cm,
                measured_at,
                qa,
                now()
            FROM input
            ON CONFLICT (source, station_id) DO UPDATE SET
                station_name = EXCLUDED.station_name,
                geom = EXCLUDED.geom,
                depth_cm = EXCLUDED.depth_cm,
                measured_at = EXCLUDED.measured_at,
                qa = EXCLUDED.qa,
                imported_at = now()
            WHERE EXCLUDED.measured_at >= snow_observation.measured_at
            RETURNING station_id
        )
        SELECT COUNT(*) FROM upserted
        "#,
    )
    .bind(&sources)
    .bind(&station_ids)
    .bind(&station_names)
    .bind(&lons)
    .bind(&lats)
    .bind(&depths)
    .bind(&measured_ats)
    .bind(&qas)
    .fetch_one(conn)
    .await?;

    Ok(updated.0.max(0) as u64)
}

/// Récupère les dernières observations des stations ECCC/SWOB et les met à
/// jour dans `snow_observation`. Appelée par l'import horaire, et à la demande
/// par le panneau d'un point si la table est encore vide (notamment en dev).
pub async fn fetch_swob_station_observations(conn: &PgPool) {
    let client = match Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("veloinfo (+https://veloinfo.quebec)")
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!(
                "Neige au sol (stations) : impossible de créer le client HTTP : {}",
                error
            );
            return;
        }
    };

    let start = Utc::now() - ChronoDuration::minutes(SWOB_WINDOW_MINUTES);
    let mut latest: HashMap<String, StationObservation> = HashMap::new();
    let mut offset = 0usize;
    let mut fetched = 0usize;
    let mut pages = 0usize;

    loop {
        let response = match fetch_swob_page(&client, start, offset).await {
            Ok(response) => response,
            Err(error) => {
                eprintln!(
                    "Neige au sol (stations) : observations ECCC/SWOB indisponibles : {}",
                    error
                );
                return;
            }
        };
        pages += 1;
        let returned = response.features.len();
        fetched += returned;

        for observation in parse_swob_features(&response.features) {
            let replace = latest
                .get(&observation.station_id)
                .map(|previous| {
                    observation.measured_at > previous.measured_at
                        || (observation.measured_at == previous.measured_at
                            && observation.qa.unwrap_or(-1) > previous.qa.unwrap_or(-1))
                })
                .unwrap_or(true);
            if replace {
                latest.insert(observation.station_id.clone(), observation);
            }
        }

        if returned < SWOB_PAGE_SIZE {
            break;
        }
        if let Some(matched) = response.number_matched {
            if fetched >= matched {
                break;
            }
        }
        if pages >= SWOB_MAX_PAGES {
            break;
        }
        offset += SWOB_PAGE_SIZE;
    }

    let mut observations: Vec<StationObservation> = latest.into_values().collect();
    observations.sort_by(|left, right| left.station_id.cmp(&right.station_id));

    if observations.is_empty() {
        eprintln!("Neige au sol (stations) : aucune observation exploitable");
        return;
    }

    match update_snow_observations(conn, &observations).await {
        Ok(updated) => {
            if let Err(error) = sqlx::query(
                "DELETE FROM snow_observation WHERE measured_at < now() - interval '7 days'",
            )
            .execute(conn)
            .await
            {
                eprintln!(
                    "Neige au sol (stations) : erreur de nettoyage des anciennes observations : {}",
                    error
                );
            }
            println!(
                "Neige au sol (stations) : {} observations ECCC/SWOB importées ({} lignes lues, {} page(s), {} mises à jour)",
                observations.len(),
                fetched,
                pages,
                updated
            );
        }
        Err(error) => eprintln!(
            "Neige au sol (stations) : erreur de mise à jour : {}",
            error
        ),
    }
}

#[derive(Debug)]
struct SnowGrid {
    width: usize,
    height: usize,
    left: f64,
    top: f64,
    pixel_width: f64,
    pixel_height: f64,
    pixels: Vec<f32>,
}

impl SnowGrid {
    /// Échantillonne la maille contenant le point (nearest neighbour).
    /// Retourne la profondeur en cm, ou `None` si le point est hors grille ou
    /// si la valeur est invalide.
    fn sample_depth_cm(&self, lon: f64, lat: f64) -> Option<f64> {
        if !lon.is_finite() || !lat.is_finite() {
            return None;
        }

        let col = ((lon - self.left) / self.pixel_width).floor();
        let row = ((self.top - lat) / self.pixel_height).floor();
        if col < 0.0 || row < 0.0 {
            return None;
        }
        let col = col as usize;
        let row = row as usize;
        if col >= self.width || row >= self.height {
            return None;
        }

        let depth_m = f64::from(*self.pixels.get(row * self.width + col)?);
        if !depth_m.is_finite() || depth_m < 0.0 {
            return None;
        }
        Some(depth_m * 100.0)
    }
}

fn depth_is_snow(depth_cm: f64) -> bool {
    depth_cm.is_finite() && depth_cm >= MIN_SNOW_DEPTH_CM
}

fn read_u16(data: &[u8], little_endian: bool, offset: usize) -> Result<u16, String> {
    let bytes: [u8; 2] = data
        .get(offset..offset + 2)
        .ok_or_else(|| "TIFF tronqué".to_string())?
        .try_into()
        .unwrap();
    Ok(if little_endian {
        u16::from_le_bytes(bytes)
    } else {
        u16::from_be_bytes(bytes)
    })
}

fn read_u32(data: &[u8], little_endian: bool, offset: usize) -> Result<u32, String> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .ok_or_else(|| "TIFF tronqué".to_string())?
        .try_into()
        .unwrap();
    Ok(if little_endian {
        u32::from_le_bytes(bytes)
    } else {
        u32::from_be_bytes(bytes)
    })
}

fn read_tag_values(
    data: &[u8],
    little_endian: bool,
    typ: u16,
    count: usize,
    value_pos: usize,
) -> Result<Vec<f64>, String> {
    let element_size = match typ {
        3 => 2,  // SHORT
        4 => 4,  // LONG
        11 => 4, // FLOAT
        12 => 8, // DOUBLE
        _ => return Err(format!("type de tag TIFF non pris en charge : {typ}")),
    };
    let total_size = element_size * count;
    let start = if total_size <= 4 {
        value_pos
    } else {
        read_u32(data, little_endian, value_pos)? as usize
    };
    if start
        .checked_add(total_size)
        .map_or(true, |end| end > data.len())
    {
        return Err("valeur de tag TIFF hors limites".to_string());
    }

    let mut values = Vec::with_capacity(count);
    for index in 0..count {
        let pos = start + index * element_size;
        let value = match typ {
            3 => f64::from(read_u16(data, little_endian, pos)?),
            4 => f64::from(read_u32(data, little_endian, pos)?),
            11 => {
                let bytes: [u8; 4] = data[pos..pos + 4].try_into().unwrap();
                f64::from(if little_endian {
                    f32::from_le_bytes(bytes)
                } else {
                    f32::from_be_bytes(bytes)
                })
            }
            12 => {
                let bytes: [u8; 8] = data[pos..pos + 8].try_into().unwrap();
                if little_endian {
                    f64::from_le_bytes(bytes)
                } else {
                    f64::from_be_bytes(bytes)
                }
            }
            _ => unreachable!(),
        };
        values.push(value);
    }
    Ok(values)
}

/// Lit le GeoTIFF (float32, non compressé, une bande) renvoyé par GeoMet.
fn parse_geotiff(data: &[u8]) -> Result<SnowGrid, String> {
    if data.len() < 8 {
        return Err("réponse TIFF vide ou tronquée".to_string());
    }
    let little_endian = match &data[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Err("réponse WCS : ce n'est pas un fichier TIFF".to_string()),
    };
    if read_u16(data, little_endian, 2)? != 42 {
        return Err("en-tête TIFF invalide".to_string());
    }
    let ifd_offset = read_u32(data, little_endian, 4)? as usize;
    let entry_count = read_u16(data, little_endian, ifd_offset)? as usize;
    let entries_start = ifd_offset + 2;

    let mut tags: HashMap<u16, Vec<f64>> = HashMap::new();
    for index in 0..entry_count {
        let pos = entries_start + index * 12;
        if pos + 12 > data.len() {
            return Err("répertoire TIFF tronqué".to_string());
        }
        let tag = read_u16(data, little_endian, pos)?;
        let typ = read_u16(data, little_endian, pos + 2)?;
        let count = read_u32(data, little_endian, pos + 4)? as usize;
        if matches!(tag, 256 | 257 | 258 | 259 | 273 | 277 | 279 | 339 | 33550 | 33922) {
            let values = read_tag_values(data, little_endian, typ, count, pos + 8)?;
            tags.insert(tag, values);
        }
    }

    let first = |tag: u16| -> Result<f64, String> {
        tags.get(&tag)
            .and_then(|values| values.first().copied())
            .ok_or_else(|| format!("tag TIFF manquant : {tag}"))
    };

    let width = first(256)? as usize;
    let height = first(257)? as usize;
    if width == 0 || height == 0 {
        return Err("dimensions TIFF invalides".to_string());
    }
    if first(258)? != 32.0
        || first(277).unwrap_or(1.0) != 1.0
        || first(259)? != 1.0
        || first(339)? != 3.0
    {
        return Err("format TIFF non pris en charge (float32 non compressé attendu)".to_string());
    }

    let scale = tags
        .get(&33550)
        .ok_or_else(|| "échelle GeoTIFF manquante".to_string())?;
    let tiepoint = tags
        .get(&33922)
        .ok_or_else(|| "point de référence GeoTIFF manquant".to_string())?;
    if scale.len() < 2 || tiepoint.len() < 6 {
        return Err("géoréférencement GeoTIFF incomplet".to_string());
    }
    let pixel_width = scale[0];
    let pixel_height = scale[1];
    if !pixel_width.is_finite()
        || !pixel_height.is_finite()
        || pixel_width <= 0.0
        || pixel_height <= 0.0
    {
        return Err("échelle GeoTIFF invalide".to_string());
    }
    let left = tiepoint[3] - tiepoint[0] * pixel_width;
    let top = tiepoint[4] + tiepoint[1] * pixel_height;

    let strip_offsets = tags
        .get(&273)
        .ok_or_else(|| "offsets de bandes TIFF manquants".to_string())?;
    let strip_counts = tags
        .get(&279)
        .ok_or_else(|| "tailles de bandes TIFF manquantes".to_string())?;
    if strip_offsets.len() != strip_counts.len() {
        return Err("bandes TIFF incohérentes".to_string());
    }

    let expected_pixels = width
        .checked_mul(height)
        .ok_or_else(|| "dimensions TIFF trop grandes".to_string())?;
    let mut pixels = Vec::with_capacity(expected_pixels);
    for (offset, count) in strip_offsets.iter().zip(strip_counts) {
        let start = *offset as usize;
        let byte_count = *count as usize;
        if byte_count % 4 != 0
            || start
                .checked_add(byte_count)
                .map_or(true, |end| end > data.len())
        {
            return Err("bande TIFF invalide".to_string());
        }
        for chunk in data[start..start + byte_count].chunks_exact(4) {
            let bytes: [u8; 4] = chunk.try_into().unwrap();
            let value = if little_endian {
                f32::from_le_bytes(bytes)
            } else {
                f32::from_be_bytes(bytes)
            };
            pixels.push(value);
        }
    }
    if pixels.len() != expected_pixels {
        return Err(format!(
            "nombre de pixels TIFF inattendu ({} au lieu de {})",
            pixels.len(),
            expected_pixels
        ));
    }

    Ok(SnowGrid {
        width,
        height,
        left,
        top,
        pixel_width,
        pixel_height,
        pixels,
    })
}

async fn fetch_city_points(conn: &PgPool) -> Result<Vec<CityPoint>, sqlx::Error> {
    sqlx::query_as::<_, CityPoint>(
        r#"
        SELECT DISTINCT ON (name)
            name,
            ST_X(ST_Transform(ST_PointOnSurface(geom), 4326)) AS lon,
            ST_Y(ST_Transform(ST_PointOnSurface(geom), 4326)) AS lat
        FROM city
        WHERE name IS NOT NULL
        ORDER BY name
        "#,
    )
    .fetch_all(conn)
    .await
}

async fn fetch_caldas_grid(
    client: &Client,
    min_lon: f64,
    max_lon: f64,
    min_lat: f64,
    max_lat: f64,
) -> Result<SnowGrid, String> {
    let lat_subset = format!("Lat({min_lat:.5},{max_lat:.5})");
    let lon_subset = format!("Long({min_lon:.5},{max_lon:.5})");
    let mut url = reqwest::Url::parse(WCS_URL).map_err(|error| format!("URL GeoMet : {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("SERVICE", "WCS");
        query.append_pair("VERSION", "2.0.1");
        query.append_pair("REQUEST", "GetCoverage");
        query.append_pair("COVERAGEID", CALDAS_COVERAGE);
        query.append_pair("FORMAT", "image/tiff");
        query.append_pair("SUBSETTINGCRS", "EPSG:4326");
        query.append_pair("SUBSET", &lat_subset);
        query.append_pair("SUBSET", &lon_subset);
    }

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("requête WCS GeoMet : {error}"))?;
    if !response.status().is_success() {
        return Err(format!("statut HTTP GeoMet : {}", response.status()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("lecture réponse GeoMet : {error}"))?;
    parse_geotiff(bytes.as_ref())
}

/// Met à jour `city_snow` pour les villes résolues et retourne les villes
/// dont l'état a changé. Les villes absentes de `states` (donnée manquante)
/// conservent leur état précédent.
async fn update_city_snow(
    conn: &PgPool,
    states: &[(String, bool)],
) -> Result<Vec<String>, sqlx::Error> {
    let names: Vec<String> = states.iter().map(|(name, _)| name.clone()).collect();
    let snow: Vec<bool> = states.iter().map(|(_, snow)| *snow).collect();

    sqlx::query_scalar(
        r#"
        WITH input(name, snow) AS (
            SELECT * FROM unnest($1::text[], $2::boolean[])
        ),
        deleted AS (
            DELETE FROM city_snow cs
            USING input i
            WHERE cs.city_name = i.name AND NOT i.snow
            RETURNING cs.city_name
        ),
        inserted AS (
            INSERT INTO city_snow (city_name)
            SELECT i.name
            FROM input i
            WHERE i.snow
            ON CONFLICT (city_name) DO NOTHING
            RETURNING city_name
        )
        SELECT city_name FROM deleted
        UNION ALL
        SELECT city_name FROM inserted
        "#,
    )
    .bind(names)
    .bind(snow)
    .fetch_all(conn)
    .await
}

/// Importe les observations ponctuelles des stations ECCC/SWOB (pour les
/// détails affichés au clic sur un point) puis la neige au sol pour toutes les
/// villes depuis l'analyse ECCC CaLDAS-NSRPS (grille 2,5 km) publiée par
/// GeoMet.
///
/// En cas d'échec réseau ou de réponse invalide, l'état précédent est
/// conservé. Si des villes changent d'état, le cache de routage est vidé.
pub async fn fetch_snow_on_ground_data(conn: &PgPool) {
    fetch_swob_station_observations(conn).await;

    let client = match Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("veloinfo (+https://veloinfo.quebec)")
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!(
                "Neige au sol : impossible de créer le client HTTP : {}",
                error
            );
            return;
        }
    };

    let cities = match fetch_city_points(conn).await {
        Ok(cities) => cities,
        Err(error) => {
            eprintln!("Neige au sol : impossible de lire les villes : {}", error);
            return;
        }
    };
    if cities.is_empty() {
        eprintln!("Neige au sol : aucune ville trouvée");
        return;
    }

    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    for city in &cities {
        if city.lon.is_finite() && city.lat.is_finite() {
            min_lon = min_lon.min(city.lon);
            max_lon = max_lon.max(city.lon);
            min_lat = min_lat.min(city.lat);
            max_lat = max_lat.max(city.lat);
        }
    }
    if !min_lon.is_finite() {
        eprintln!("Neige au sol : coordonnées de villes invalides");
        return;
    }

    let grid = match fetch_caldas_grid(
        &client,
        min_lon - BBOX_MARGIN_DEG,
        max_lon + BBOX_MARGIN_DEG,
        min_lat - BBOX_MARGIN_DEG,
        max_lat + BBOX_MARGIN_DEG,
    )
    .await
    {
        Ok(grid) => grid,
        Err(error) => {
            eprintln!("Neige au sol : analyse ECCC indisponible : {}", error);
            return;
        }
    };

    let mut states = Vec::with_capacity(cities.len());
    let mut snowy = 0usize;
    let mut missing = 0usize;
    for city in &cities {
        match grid.sample_depth_cm(city.lon, city.lat) {
            Some(depth_cm) => {
                let snow = depth_is_snow(depth_cm);
                if snow {
                    snowy += 1;
                }
                states.push((city.name.clone(), snow));
            }
            None => missing += 1,
        }
    }
    if states.is_empty() {
        eprintln!("Neige au sol : aucune valeur exploitable, état précédent conservé");
        return;
    }

    match update_city_snow(conn, &states).await {
        Ok(changed) => {
            println!(
                "Neige au sol importée depuis ECCC (CaLDAS 2,5 km) : {}/{} villes ({} enneigées, {} sans donnée), {} changement(s)",
                states.len(),
                cities.len(),
                snowy,
                missing,
                changed.len()
            );
            if !changed.is_empty() {
                Edge::clear_all_cache().await;
            }
        }
        Err(error) => eprintln!("Neige au sol : erreur de mise à jour : {}", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_entry(buf: &mut Vec<u8>, tag: u16, typ: u16, count: u32, value: u32) {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&typ.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn build_test_tiff() -> Vec<u8> {
        // Grille 2x2, pixel 0,1° x 0,1°, coin haut gauche (-74, 46).
        let width = 2u32;
        let height = 2u32;
        let pixels: [f32; 4] = [0.0, 0.02, 0.5, 1.5];
        let entry_count = 10u16;
        let data_start = 8 + 2 + u32::from(entry_count) * 12 + 4;
        let pixel_bytes = (pixels.len() * 4) as u32;
        let scale_offset = data_start + pixel_bytes;
        let tiepoint_offset = scale_offset + 3 * 8;

        let mut buf = Vec::new();
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&entry_count.to_le_bytes());

        push_entry(&mut buf, 256, 4, 1, width);
        push_entry(&mut buf, 257, 4, 1, height);
        push_entry(&mut buf, 258, 3, 1, 32);
        push_entry(&mut buf, 259, 3, 1, 1);
        push_entry(&mut buf, 273, 4, 1, data_start);
        push_entry(&mut buf, 277, 3, 1, 1);
        push_entry(&mut buf, 279, 4, 1, pixel_bytes);
        push_entry(&mut buf, 339, 3, 1, 3);
        push_entry(&mut buf, 33550, 12, 3, scale_offset);
        push_entry(&mut buf, 33922, 12, 6, tiepoint_offset);
        buf.extend_from_slice(&0u32.to_le_bytes());

        for value in pixels {
            buf.extend_from_slice(&value.to_le_bytes());
        }
        for value in [0.1f64, 0.1, 0.0] {
            buf.extend_from_slice(&value.to_le_bytes());
        }
        for value in [0.0f64, 0.0, 0.0, -74.0, 46.0, 0.0] {
            buf.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(buf.len(), (tiepoint_offset + 6 * 8) as usize);
        buf
    }

    #[test]
    fn lit_un_geotiff_float_et_echantillonne() {
        let grid = parse_geotiff(&build_test_tiff()).unwrap();
        let assert_depth = |lon: f64, lat: f64, expected: f64| {
            let actual = grid.sample_depth_cm(lon, lat).unwrap();
            assert!((actual - expected).abs() < 1e-3, "{actual} != {expected}");
        };
        assert_depth(-73.95, 45.95, 0.0);
        assert_depth(-73.85, 45.95, 2.0);
        assert_depth(-73.95, 45.85, 50.0);
        assert_depth(-73.85, 45.85, 150.0);
        assert_eq!(grid.sample_depth_cm(-75.0, 45.95), None);
        assert_eq!(grid.sample_depth_cm(-73.95, 47.0), None);
    }

    #[test]
    fn rejette_une_reponse_qui_n_est_pas_un_tiff() {
        assert!(parse_geotiff(b"<html>erreur</html>").is_err());
        assert!(parse_geotiff(b"II").is_err());
    }

    #[test]
    fn seuil_de_neige_au_sol() {
        assert!(!depth_is_snow(0.0));
        assert!(!depth_is_snow(0.5));
        assert!(depth_is_snow(1.0));
        assert!(depth_is_snow(12.0));
        assert!(!depth_is_snow(-1.0));
    }

    #[test]
    fn convertit_les_unites_de_neige() {
        assert_eq!(snow_depth_to_cm(12.0, Some("cm")), Some(12.0));
        assert_eq!(snow_depth_to_cm(12.0, None), Some(12.0));
        assert_eq!(snow_depth_to_cm(120.0, Some("mm")), Some(12.0));
        assert_eq!(snow_depth_to_cm(0.12, Some("m")), Some(12.0));
        assert_eq!(snow_depth_to_cm(-1.0, Some("cm")), None);
        assert_eq!(snow_depth_to_cm(12.0, Some("pouces")), None);
    }

    #[test]
    fn garde_la_plus_recente_observation_par_station() {
        let features: Vec<SwobFeature> = serde_json::from_value(serde_json::json!([
            {
                "geometry": {"coordinates": [-73.579185, 45.504926, 72.583]},
                "properties": {
                    "date_tm-value": "2026-12-29T13:45:00.000Z",
                    "stn_nam-value": "MCTAVISH",
                    "tc_id-value": "WTA",
                    "snw_dpth": 17,
                    "snw_dpth-uom": "cm",
                    "snw_dpth-qa": 100
                }
            },
            {
                "geometry": {"coordinates": [-73.579185, 45.504926, 72.583]},
                "properties": {
                    "date_tm-value": "2026-12-29T13:48:00.000Z",
                    "stn_nam-value": "MCTAVISH",
                    "tc_id-value": "WTA",
                    "snw_dpth": 18,
                    "snw_dpth-uom": "cm",
                    "snw_dpth-qa": 100
                }
            },
            {
                "geometry": {"coordinates": [-73.6782, 45.166722]},
                "properties": {
                    "date_tm-value": "2026-12-29T13:48:00.000Z",
                    "stn_nam-value": "STE-CLOTILDE",
                    "tc_id-value": "WIT",
                    "snw_dpth": -1,
                    "snw_dpth-uom": "cm",
                    "snw_dpth-qa": 0
                }
            }
        ]))
        .unwrap();
        let observations = parse_swob_features(&features);

        assert_eq!(observations.len(), 1);
        assert_eq!(observations[0].station_id, "WTA");
        assert_eq!(observations[0].depth_cm, 18.0);
        assert_eq!(observations[0].lon, -73.579185);
        assert_eq!(observations[0].lat, 45.504926);
    }
}
