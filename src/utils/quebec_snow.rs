use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashSet;
use std::time::Duration;

// Service ArcGIS public de la Ville de Québec. Les couches proviennent de la
// carte Info-Déneigement :
// https://www.ville.quebec.qc.ca/citoyens/deneigement/info-deneigement.aspx
//
// Contrairement à Info Neige, il n'y a pas d'API documentée : on interroge le
// FeatureServer public utilisé par la carte. Le service peut changer sans
// préavis. Les données sont publiées sous licence CC BY 4.0.
const OPERATION_QUERY_URL: &str = "https://services1.arcgis.com/4GCvRJNX6LNyFVQ0/arcgis/rest/services/CI_OPERATION_DENEIGEMENT_VUE_PUBLIC/FeatureServer/1/query";
const LIGHTS_QUERY_URL: &str = "https://services1.arcgis.com/4GCvRJNX6LNyFVQ0/arcgis/rest/services/CI_OPERATION_DENEIGEMENT_VUE_PUBLIC/FeatureServer/0/query";

const OPERATION_FIELDS: &str = "OBJECTID,CODE,NOM,STATUT";
const LIGHTS_FIELDS: &str = "OBJECTID,STATION_NO,STATUT,STATIONNEMENT";

// Taille de page demandée à ArcGIS (maxRecordCount du service : 2 000).
const PAGE_SIZE: usize = 2_000;

// Garde-fou contre une pagination qui ne progresserait pas.
const MAX_FEATURES: usize = 50_000;

// La couche des feux clignotants couvre tout le territoire. Une réponse
// nettement plus petite signale un service en erreur : on conserve alors
// l'import précédent plutôt que d'effacer la couche.
const MIN_LIGHTS: usize = 500;

// Les géométries de Québec sont des polygones : on insère par lots plus
// petits que pour les lignes de Montréal afin de limiter la taille requête.
const INSERT_CHUNK: usize = 500;

#[derive(Debug, PartialEq)]
struct SnowFeature {
    id: i64,
    kind: &'static str,
    name: Option<String>,
    raw_status: Option<String>,
    detail: Option<String>,
    geometry: String,
}

fn prop_string(props: &Value, key: &str) -> Option<String> {
    props
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Convertit une feature GeoJSON d'ArcGIS en ligne prête pour l'insertion.
fn feature_from_json(value: &Value, kind: &'static str) -> Option<SnowFeature> {
    let props = value.get("properties")?;
    let id = value
        .get("id")
        .and_then(Value::as_i64)
        .or_else(|| props.get("OBJECTID").and_then(Value::as_i64))?;

    let geometry = value.get("geometry")?;
    if geometry.is_null() {
        return None;
    }
    let geometry = serde_json::to_string(geometry).ok()?;

    let (name, raw_status, detail) = match kind {
        "operation" => (
            prop_string(props, "NOM"),
            prop_string(props, "STATUT"),
            None,
        ),
        "light" => {
            let station = prop_string(props, "STATION_NO");
            let name = Some(match station {
                Some(station) => format!("Feu clignotant {station}"),
                None => "Feu clignotant".to_string(),
            });
            (
                name,
                prop_string(props, "STATUT"),
                prop_string(props, "STATIONNEMENT"),
            )
        }
        _ => return None,
    };

    Some(SnowFeature {
        id,
        kind,
        name,
        raw_status,
        detail,
        geometry,
    })
}

struct Page {
    features: Vec<SnowFeature>,
    raw_count: usize,
}

async fn fetch_page(
    client: &reqwest::Client,
    url: &str,
    fields: &str,
    kind: &'static str,
    offset: usize,
) -> Result<Page, String> {
    let response = client
        .get(url)
        .query(&[
            ("where", "1=1".to_string()),
            ("outFields", fields.to_string()),
            ("returnGeometry", "true".to_string()),
            ("outSR", "4326".to_string()),
            ("f", "geojson".to_string()),
            ("orderByFields", "OBJECTID".to_string()),
            ("resultOffset", offset.to_string()),
            ("resultRecordCount", PAGE_SIZE.to_string()),
        ])
        .send()
        .await
        .map_err(|error| format!("requête ArcGIS : {error}"))?;

    if !response.status().is_success() {
        return Err(format!("statut HTTP {}", response.status()));
    }

    let json: Value = response
        .json()
        .await
        .map_err(|error| format!("réponse JSON invalide : {error}"))?;

    if let Some(error) = json.get("error") {
        return Err(format!("erreur ArcGIS : {error}"));
    }

    let raw = json
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| "réponse sans liste de features".to_string())?;

    Ok(Page {
        features: raw
            .iter()
            .filter_map(|feature| feature_from_json(feature, kind))
            .collect(),
        raw_count: raw.len(),
    })
}

/// Parcourt toutes les pages du service. `exceededTransferLimit` n'est pas
/// fiable en GeoJSON : on s'arrête quand une page est incomplète.
async fn fetch_all(
    client: &reqwest::Client,
    url: &str,
    fields: &str,
    kind: &'static str,
) -> Result<Vec<SnowFeature>, String> {
    let mut features = Vec::new();
    let mut offset = 0;

    loop {
        let page = fetch_page(client, url, fields, kind, offset).await?;
        let received = page.raw_count;
        features.extend(page.features);

        if received < PAGE_SIZE || features.len() >= MAX_FEATURES {
            break;
        }
        offset += received;
    }

    let mut seen = HashSet::new();
    features.retain(|feature| seen.insert(feature.id));
    Ok(features)
}

/// Remplace uniquement les objets de Québec : les tronçons de Montréal sont
/// importés séparément par `info_neige`. Les lecteurs voient soit l'ancien
/// import, soit le nouveau.
async fn replace_quebec(conn: &PgPool, features: &[SnowFeature]) -> Result<(), sqlx::Error> {
    let mut tx = conn.begin().await?;

    sqlx::query("DELETE FROM snow_removal WHERE city = 'quebec'")
        .execute(&mut *tx)
        .await?;

    for chunk in features.chunks(INSERT_CHUNK) {
        let ids: Vec<i64> = chunk.iter().map(|feature| feature.id).collect();
        let kinds: Vec<&str> = chunk.iter().map(|feature| feature.kind).collect();
        let names: Vec<Option<String>> =
            chunk.iter().map(|feature| feature.name.clone()).collect();
        let raw_statuses: Vec<Option<String>> =
            chunk.iter().map(|feature| feature.raw_status.clone()).collect();
        let details: Vec<Option<String>> =
            chunk.iter().map(|feature| feature.detail.clone()).collect();
        let geometries: Vec<&str> = chunk
            .iter()
            .map(|feature| feature.geometry.as_str())
            .collect();

        sqlx::query(
            r#"
            INSERT INTO snow_removal (id, city, kind, name, raw_status, detail, geom)
            SELECT id, 'quebec', kind, name, raw_status, detail,
                   ST_Transform(ST_SetSRID(ST_GeomFromGeoJSON(geom), 4326), 3857)
            FROM unnest($1::bigint[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[])
                 AS t(id, kind, name, raw_status, detail, geom)
            "#,
        )
        .bind(ids)
        .bind(kinds)
        .bind(names)
        .bind(raw_statuses)
        .bind(details)
        .bind(geometries)
        .execute(&mut *tx)
        .await?;
    }

    // Associe chaque feu allumé ou programmé à la rue la plus proche du réseau
    // OpenStreetMap pour colorer la rue comme sur la carte Info Neige. Un même
    // tronçon OSM n'est conservé qu'une fois, avec l'état le plus prioritaire
    // (allumé avant programmé).
    sqlx::query(
        r#"
        INSERT INTO snow_removal (id, city, kind, name, raw_status, detail, geom)
        SELECT DISTINCT ON (road.way_id)
            road.way_id,
            'quebec',
            'light_street',
            road.name,
            light.raw_status,
            light.detail,
            road.geom
        FROM snow_removal_status AS light
        JOIN LATERAL (
            SELECT t.way_id, t.name, t.geom
            FROM transportation AS t
            WHERE t.highway IN (
                'motorway', 'trunk', 'primary', 'secondary', 'tertiary',
                'motorway_link', 'trunk_link', 'primary_link',
                'secondary_link', 'tertiary_link',
                'unclassified', 'residential', 'living_street', 'service', 'road'
            )
              AND t.name IS NOT NULL
              AND btrim(t.name) <> ''
              AND t.geom && ST_Expand(light.geom, 30)
            ORDER BY t.geom <-> light.geom
            LIMIT 1
        ) AS road ON true
        WHERE light.city = 'quebec'
          AND light.kind = 'light'
          AND light.status IN ('in_progress', 'planned')
          AND ST_Distance(light.geom, road.geom) <= 30
        ORDER BY
            road.way_id,
            CASE light.status WHEN 'in_progress' THEN 0 ELSE 1 END,
            light.id
        "#,
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Télécharge l'état du déneigement de la Ville de Québec et remplace
/// l'import précédent.
///
/// En cas d'échec réseau, de réponse inattendue ou de géométries illisibles,
/// les données déjà en base sont conservées : la couche reste affichable avec
/// le dernier état connu. Une opération en cours peut légitimement être vide
/// (aucune opération en cours), mais la couche des feux clignotants doit
/// contenir le réseau complet.
pub async fn fetch_quebec_snow_data(conn: &PgPool) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("veloinfo (+https://veloinfo.quebec)")
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Error building Québec snow http client: {}", error);
            return;
        }
    };

    let operations = match fetch_all(
        &client,
        OPERATION_QUERY_URL,
        OPERATION_FIELDS,
        "operation",
    )
    .await
    {
        Ok(features) => features,
        Err(error) => {
            eprintln!("Error fetching Québec snow operations: {}", error);
            return;
        }
    };

    let lights = match fetch_all(&client, LIGHTS_QUERY_URL, LIGHTS_FIELDS, "light").await {
        Ok(features) => features,
        Err(error) => {
            eprintln!("Error fetching Québec flashing lights: {}", error);
            return;
        }
    };

    if lights.len() < MIN_LIGHTS {
        eprintln!(
            "Unexpected Québec flashing lights response ({} points); keeping previous import",
            lights.len()
        );
        return;
    }

    let operation_count = operations.len();
    let light_count = lights.len();
    let mut features = operations;
    features.extend(lights);

    match replace_quebec(conn, &features).await {
        Ok(()) => println!(
            "Done fetching Québec snow data ({} operations, {} flashing lights)",
            operation_count, light_count
        ),
        Err(error) => eprintln!("Error replacing Québec snow data: {}", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_une_operation_de_deneigement() {
        let feature: Value = serde_json::from_str(
            r#"{
                "type": "Feature",
                "id": 42,
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [[[-71.2, 46.8], [-71.21, 46.8], [-71.21, 46.81], [-71.2, 46.8]]]
                },
                "properties": {
                    "OBJECTID": 42,
                    "CODE": "OP-42",
                    "NOM": "Boulevard René-Lévesque",
                    "STATUT": "En cours"
                }
            }"#,
        )
        .unwrap();

        let snow = feature_from_json(&feature, "operation").unwrap();
        assert_eq!(snow.id, 42);
        assert_eq!(snow.kind, "operation");
        assert_eq!(snow.name.as_deref(), Some("Boulevard René-Lévesque"));
        assert_eq!(snow.raw_status.as_deref(), Some("En cours"));
        assert_eq!(snow.detail, None);
        assert!(snow.geometry.starts_with(r#"{"coordinates":"#));
    }

    #[test]
    fn lit_un_feu_clignotant() {
        let feature: Value = serde_json::from_str(
            r#"{
                "type": "Feature",
                "id": 7,
                "geometry": {"type": "Point", "coordinates": [-71.23, 46.81]},
                "properties": {
                    "OBJECTID": 7,
                    "STATION_NO": "0607",
                    "STATUT": "Allumé",
                    "STATIONNEMENT": "Interdit"
                }
            }"#,
        )
        .unwrap();

        let snow = feature_from_json(&feature, "light").unwrap();
        assert_eq!(snow.name.as_deref(), Some("Feu clignotant 0607"));
        assert_eq!(snow.raw_status.as_deref(), Some("Allumé"));
        assert_eq!(snow.detail.as_deref(), Some("Interdit"));
    }

    #[test]
    fn ignore_les_features_incompletes() {
        let sans_geometrie: Value = serde_json::from_str(
            r#"{"type":"Feature","id":1,"geometry":null,"properties":{"OBJECTID":1}}"#,
        )
        .unwrap();
        assert!(feature_from_json(&sans_geometrie, "operation").is_none());

        let sans_id: Value = serde_json::from_str(
            r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[0,0]},"properties":{}}"#,
        )
        .unwrap();
        assert!(feature_from_json(&sans_id, "operation").is_none());
    }
}
