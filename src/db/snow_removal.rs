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

use crate::VeloinfoState;

/// Statut lisible d'un code Info Neige.
///
/// Ce mapping provisoire est repris dans la vue SQL `snow_removal_status`. Il
/// est gardé ici pour documenter les codes et les tests ; une fois les codes
/// confirmés pendant une opération, seule la vue devra être modifiée.
#[cfg(test)]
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
            s.code,
            s.status
        FROM
            snow_removal_status s, bounds
        WHERE
            s.geom && bounds.geom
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
                    "code": "Number",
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
    code: i16,
    status: String,
    street: Option<String>,
}

/// Retourne le détail des tronçons cliqués, avec le nom de la rue déduit du
/// réseau OpenStreetMap (même méthode que pour les travaux).
const SNOW_REMOVAL_DETAILS_SQL: &str = r#"
SELECT
    s.id AS snow_id,
    s.code,
    s.status,
    street.name AS street
FROM snow_removal_status AS s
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
WHERE s.id = ANY($1::bigint[])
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
    let ids: Vec<i64> = params
        .get("ids")
        .map(|raw| {
            raw.split(',')
                .filter_map(|id| id.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default();

    if ids.is_empty() {
        return Json(json!({ "segments": [] }));
    }

    let rows = match sqlx::query_as::<_, SnowRemovalRow>(SNOW_REMOVAL_DETAILS_SQL)
        .bind(&ids)
        .fetch_all(&state.conn)
        .await
    {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("Error getting snow removal details: {}", error);
            Vec::new()
        }
    };

    Json(json!({ "segments": rows }))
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
}
