use std::env;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::prelude::FromRow;
use sqlx::Row;

use crate::utils::info_neige::{fetch_info_neige_details, InfoNeigeDetails};
use crate::VeloinfoState;

/// Statut lisible d'un code Info Neige.
///
/// Ce mapping provisoire est repris dans la vue SQL `snow_removal_status`. Il
/// est gardé ici pour documenter les codes et les tests ; une fois les codes
/// confirmés pendant une opération, seule la vue devra être modifiée.
#[cfg(test)]
pub fn status_for_code(code: i16) -> &'static str {
    match code {
        0 => "no_info",
        1 | 2 => "completed",
        3 | 6 => "planned",
        4 | 7 => "in_progress",
        5 => "not_planned",
        _ => "other",
    }
}

pub async fn snow_removal_mvt(
    State(state): State<VeloinfoState>,
    Path((z, x, y)): Path<(i32, i32, i32)>,
) -> impl IntoResponse {
    let conn = &state.conn;

    let query = r#"
    WITH bounds AS (
        SELECT ST_TileEnvelope($1, $2, $3) AS geom
    ),
    mvtgeom AS (
        SELECT
            ST_AsMVTGeom(s.geom, bounds.geom, 4096, 64, true) AS geom,
            s.id AS snow_id,
            s.city,
            s.kind,
            s.status
        FROM
            snow_removal_status s, bounds
        WHERE
            s.geom && bounds.geom
            -- À Québec, les feux clignotants existent en permanence : on
            -- affiche ceux qui sont allumés (interdiction de stationnement)
            -- et ceux qui sont programmés pour une prochaine opération, sans
            -- couvrir la carte des feux éteints ou hors service. Les rues
            -- associées (light_street) suivent les mêmes états.
            AND (s.kind NOT IN ('light', 'light_street')
                 OR s.status IN ('in_progress', 'planned'))
    )
    SELECT ST_AsMVT(mvtgeom.*, 'snow_removal', 4096, 'geom')
    FROM mvtgeom;
    "#;

    let result = sqlx::query(query)
        .bind(z)
        .bind(x)
        .bind(y)
        .fetch_one(conn)
        .await;

    match result {
        Ok(row) => {
            let mvt: Option<Vec<u8>> = row.try_get(0).ok();
            match mvt {
                Some(tile) if !tile.is_empty() => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile")
                    .header(header::CACHE_CONTROL, "no-store, no-cache, must-revalidate")
                    .body(Body::from(tile))
                    .unwrap()
                    .into_response(),
                _ => Response::builder()
                    .status(StatusCode::NO_CONTENT)
                    .body(Body::empty())
                    .unwrap()
                    .into_response(),
            }
        }
        Err(error) => {
            eprintln!("Error fetching snow removal tile: {}", error);
            (StatusCode::INTERNAL_SERVER_ERROR, "Error fetching tile").into_response()
        }
    }
}

/// TileJSON de la couche « chargement de la neige ».
///
/// L'URL des tuiles contient une version qui change à chaque import réussi :
/// le navigateur et un éventuel CDN renouvellent donc leurs tuiles sans qu'on
/// dépende du cache de Martin.
pub async fn snow_removal(State(state): State<VeloinfoState>) -> impl IntoResponse {
    let version = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COALESCE(EXTRACT(EPOCH FROM MAX(imported_at))::bigint, 0), COUNT(*)::bigint FROM snow_removal",
    )
    .fetch_one(&state.conn)
    .await
    .unwrap_or((0, 0));

    let tiles = format!(
        "{}/snow_removal/{{z}}/{{x}}/{{y}}?v={}-{}",
        env::var("VELOINFO_URL").unwrap(),
        version.0,
        version.1
    );

    let tilejson = json!({
        "tilejson": "3.0.0",
        "name": "snow_removal",
        "tiles": [tiles],
        "vector_layers": [
            {
                "id": "snow_removal",
                "fields": {
                    "snow_id": "Number",
                    "city": "String",
                    "kind": "String",
                    "status": "String"
                },
                "minzoom": 11,
                "maxzoom": 22
            }
        ]
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store, no-cache, must-revalidate")
        .body(Body::from(tilejson.to_string()))
        .unwrap()
        .into_response()
}

#[derive(Debug, Serialize, FromRow)]
struct SnowRemovalRow {
    snow_id: i64,
    city: String,
    kind: String,
    status: String,
    raw_status: Option<String>,
    detail: Option<String>,
    name: Option<String>,
    street: Option<String>,
}

#[derive(Debug, Serialize)]
struct SnowRemovalSegment {
    #[serde(flatten)]
    row: SnowRemovalRow,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<InfoNeigeDetails>,
}

/// Clé d'un objet de la couche : les identifiants ne sont uniques que par
/// ville et par type. Le client envoie `ids=montreal:street:123,quebec:light:7`.
#[derive(Debug, PartialEq)]
struct SegmentKey {
    city: String,
    kind: String,
    id: i64,
}

fn parse_keys(raw: &str) -> Vec<SegmentKey> {
    raw.split(',')
        .filter_map(|part| {
            let mut pieces = part.trim().split(':');
            let city = pieces.next()?.trim();
            let kind = pieces.next()?.trim();
            let id = pieces.next()?.trim().parse::<i64>().ok()?;
            if pieces.next().is_some() || city.is_empty() || kind.is_empty() {
                return None;
            }
            Some(SegmentKey {
                city: city.to_string(),
                kind: kind.to_string(),
                id,
            })
        })
        .collect()
}

/// Retourne le détail des objets cliqués, avec le nom de la rue fourni par la
/// source (Québec) ou déduit du réseau OpenStreetMap (Montréal, même méthode
/// que pour les travaux).
const SNOW_REMOVAL_DETAILS_SQL: &str = r#"
SELECT
    s.id AS snow_id,
    s.city,
    s.kind,
    s.status,
    s.raw_status,
    s.detail,
    s.name,
    street.name AS street
FROM snow_removal_status AS s
JOIN unnest($1::text[], $2::text[], $3::bigint[]) AS k(city, kind, id)
    ON s.city = k.city AND s.kind = k.kind AND s.id = k.id
LEFT JOIN LATERAL (
    SELECT candidate.name
    FROM (
        (
            SELECT t.name, t.geom
            FROM transportation AS t
            WHERE t.name IS NOT NULL
              AND btrim(t.name) <> ''
            ORDER BY t.geom <-> s.geom
            LIMIT 1
        )
        UNION ALL
        (
            SELECT aw.name, aw.geom
            FROM all_way AS aw
            WHERE aw.name IS NOT NULL
              AND btrim(aw.name) <> ''
            ORDER BY aw.geom <-> s.geom
            LIMIT 1
        )
    ) AS candidate
    ORDER BY candidate.geom <-> s.geom
    LIMIT 1
) AS street ON true
ORDER BY
    CASE s.status
        WHEN 'in_progress' THEN 0
        WHEN 'planned' THEN 1
        ELSE 2
    END,
    street.name NULLS LAST
LIMIT 30
"#;

pub async fn snow_removal_details(
    Query(params): Query<std::collections::HashMap<String, String>>,
    State(state): State<VeloinfoState>,
) -> Json<Value> {
    let keys = params
        .get("ids")
        .map(|raw| parse_keys(raw))
        .unwrap_or_default();

    if keys.is_empty() {
        return Json(json!({ "segments": [] }));
    }

    let cities: Vec<&str> = keys.iter().map(|key| key.city.as_str()).collect();
    let kinds: Vec<&str> = keys.iter().map(|key| key.kind.as_str()).collect();
    let ids: Vec<i64> = keys.iter().map(|key| key.id).collect();

    let rows = match sqlx::query_as::<_, SnowRemovalRow>(SNOW_REMOVAL_DETAILS_SQL)
        .bind(cities)
        .bind(kinds)
        .bind(ids)
        .fetch_all(&state.conn)
        .await
    {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("Error getting snow removal details: {}", error);
            Vec::new()
        }
    };

    // Les tronçons montréalais sont identifiés par leur numéro Géobase dans
    // Info Neige : on complète chaque ligne avec les côtés et l'horaire de
    // ramassage quand ils sont disponibles.
    let montreal_ids: Vec<i64> = rows
        .iter()
        .filter(|row| row.city == "montreal" && row.kind == "street")
        .map(|row| row.snow_id)
        .collect();
    let details = fetch_info_neige_details(&montreal_ids).await;

    let segments = rows
        .into_iter()
        .map(|row| {
            let details = if row.city == "montreal" && row.kind == "street" {
                details.get(&row.snow_id).cloned()
            } else {
                None
            };
            SnowRemovalSegment { row, details }
        })
        .collect::<Vec<_>>();

    Json(json!({ "segments": segments }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mappe_les_codes_connus() {
        assert_eq!(status_for_code(0), "no_info");
        assert_eq!(status_for_code(1), "completed");
        assert_eq!(status_for_code(3), "planned");
        assert_eq!(status_for_code(6), "planned");
        assert_eq!(status_for_code(7), "in_progress");
        assert_eq!(status_for_code(5), "not_planned");
        assert_eq!(status_for_code(42), "other");
    }

    #[test]
    fn lit_les_cles_envoyees_par_le_client() {
        let keys = parse_keys("montreal:street:12, quebec:light:7");
        assert_eq!(
            keys,
            vec![
                SegmentKey {
                    city: "montreal".to_string(),
                    kind: "street".to_string(),
                    id: 12,
                },
                SegmentKey {
                    city: "quebec".to_string(),
                    kind: "light".to_string(),
                    id: 7,
                },
            ]
        );
    }

    #[test]
    fn ignore_les_cles_invalides() {
        assert!(parse_keys("").is_empty());
        assert!(parse_keys("montreal:street").is_empty());
        assert!(parse_keys("montreal:street:abc").is_empty());
        assert!(parse_keys("montreal:street:1:2").is_empty());
        assert!(parse_keys(":street:1").is_empty());
        assert_eq!(parse_keys("quebec:operation:3,bad").len(), 1);
    }
}
