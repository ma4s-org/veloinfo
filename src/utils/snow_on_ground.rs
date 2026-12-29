use chrono::{DateTime, NaiveDateTime, Utc};
use reqwest::Client;
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use std::time::Duration;

use crate::db::edge::Edge;
use crate::db::snow_analysis::{save_snow_grid, SnowGrid};

// Analyse de neige au sol du Service météorologique du Canada :
// CaLDAS-NSRPS (système d'assimilation de surface, grille HRDPS 2,5 km),
// publiée toutes les 3 heures dans GeoMet (WCS, données ouvertes).
const WCS_URL: &str = "https://geo.weather.gc.ca/geomet";
const CALDAS_COVERAGE: &str = "CaLDAS-NSRPS_2.5km_SnowDepth";
const CALDAS_SOURCE: &str = "eccc-caldas";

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

/// Extrait l'horodatage de l'analyse depuis le nom de fichier renvoyé par
/// GeoMet, par exemple `geomet-weather_..._SnowDepth_2026-12-29T0600Z_PT0H.tif`.
fn parse_caldas_measured_at(content_disposition: &str) -> Option<DateTime<Utc>> {
    let marker = "_SnowDepth_";
    let start = content_disposition.find(marker)? + marker.len();
    let stamp = content_disposition.get(start..start + 16)?;
    NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H%MZ")
        .ok()
        .map(|naive| naive.and_utc())
}

async fn fetch_caldas_grid(
    client: &Client,
    min_lon: f64,
    max_lon: f64,
    min_lat: f64,
    max_lat: f64,
) -> Result<(SnowGrid, DateTime<Utc>), String> {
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
    let measured_at = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_caldas_measured_at)
        .ok_or_else(|| "horodatage de l'analyse CaLDAS introuvable".to_string())?;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("lecture réponse GeoMet : {error}"))?;
    let grid = parse_geotiff(bytes.as_ref())?;
    Ok((grid, measured_at))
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

/// Importe la neige au sol pour toutes les villes depuis l'analyse ECCC
/// CaLDAS-NSRPS (grille 2,5 km) publiée par GeoMet, et conserve la grille
/// pour les détails affichés au clic sur un point (même source).
///
/// En cas d'échec réseau ou de réponse invalide, l'état précédent est
/// conservé. Si des villes changent d'état, le cache de routage est vidé.
pub async fn fetch_snow_on_ground_data(conn: &PgPool) {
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

    let (grid, measured_at) = match fetch_caldas_grid(
        &client,
        min_lon - BBOX_MARGIN_DEG,
        max_lon + BBOX_MARGIN_DEG,
        min_lat - BBOX_MARGIN_DEG,
        max_lat + BBOX_MARGIN_DEG,
    )
    .await
    {
        Ok(result) => result,
        Err(error) => {
            eprintln!("Neige au sol : analyse ECCC indisponible : {}", error);
            return;
        }
    };

    if let Err(error) = save_snow_grid(conn, CALDAS_SOURCE, measured_at, &grid).await {
        eprintln!(
            "Neige au sol : erreur d'enregistrement de la grille CaLDAS : {}",
            error
        );
    }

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
    fn lit_l_horodatage_de_l_analyse_caldas() {
        let header = "attachment; filename=\"geomet-weather_CaLDAS-NSRPS_2.5km_SnowDepth_2026-12-29T0600Z_PT0H.tif\"";
        let measured_at = parse_caldas_measured_at(header).unwrap();
        assert_eq!(measured_at.to_rfc3339(), "2026-12-29T06:00:00+00:00");
        assert!(parse_caldas_measured_at("attachment; filename=autre.tif").is_none());
    }
}
