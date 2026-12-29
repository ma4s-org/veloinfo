use std::env;

use axum::body::Body;
use axum::extract::{Path, RawQuery};
use axum::http::header;
use axum::http::Response;
use axum::response::IntoResponse;
use axum::extract::State;
use reqwest::StatusCode;

use crate::VeloinfoState;

pub async fn city_snow_mvt(
    State(state): State<VeloinfoState>,
    Path((z, x, y)): Path<(i32, i32, i32)>,
) -> impl IntoResponse {
    let conn = &state.conn;
    let tiles: Result<Option<Vec<u8>>, sqlx::Error> = sqlx::query_scalar(
        r#"        
        WITH
        bounds AS (
            SELECT ST_TileEnvelope($1, $2, $3) AS geom
        ),
        city_snow_data AS (
            SELECT
                city.name AS city_name,
                city.geom,
                (cs.city_name IS NOT NULL) AS snow
            FROM
                city
            LEFT JOIN city_snow cs ON city.name = cs.city_name
        ),
        mvtgeom AS (
            SELECT
                ST_AsMVTGeom(
                    ST_Transform(csd.geom, 3857),
                    bounds.geom
                ) AS geom,
                csd.snow
            FROM
                city_snow_data csd, bounds
            WHERE
                csd.snow
        )
        SELECT ST_AsMVT(mvtgeom.*, 'city_snow', 4096, 'geom')
        FROM mvtgeom;"#,
    )
    .bind(z)
    .bind(x)
    .bind(y)
    .fetch_one(conn)
    .await;
    match tiles {
        Ok(Some(mvt)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile")
            .header(header::CACHE_CONTROL, "no-store, no-cache, must-revalidate")
            .body(Body::from(mvt))
            .unwrap()
            .into_response(),
        Ok(None) => Response::builder() // No tile found, return empty response
            .status(StatusCode::NO_CONTENT)
            .body(Body::empty())
            .unwrap()
            .into_response(),
        Err(e) => {
            eprintln!("Error fetching tile: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "Error fetching tile").into_response()
        }
    }
}

pub async fn city_snow(RawQuery(query): RawQuery) -> impl IntoResponse {
    // Même logique que `bike_path` : on versionne l'URL des tuiles et on
    // propage `?t=...` pour que le front puisse invalider le cache quand la
    // neige change.
    let suffix = {
        let mut params = vec!["v=2".to_string()];
        if let Some(q) = query.filter(|q| !q.is_empty()) {
            params.push(q);
        }
        format!("?{}", params.join("&"))
    };
    let tilejson = serde_json::json!({
        "tilejson": "3.0.0",
        "name": "city_snow",
        "tiles": [
            format!(
                "{}/city_snow/{{z}}/{{x}}/{{y}}{}",
                env::var("VELOINFO_URL").unwrap(),
                suffix
            )
        ],
        "vector_layers": [
            {
                "id": "city_snow",
                "fields": {
                    "tags": "String",
                    "score": "Number",
                    "kind": "String",
                    "snow": "Boolean"
                },
                "minzoom": 0,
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
