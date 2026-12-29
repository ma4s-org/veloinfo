use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

/// Dernière observation de neige au sol la plus proche d'un point.
#[derive(Debug, Clone, FromRow)]
pub struct SnowObservation {
    pub source: String,
    pub station_name: String,
    pub depth_cm: f64,
    pub measured_at: DateTime<Utc>,
    pub distance_m: f64,
}

/// Retourne l'observation de neige au sol la plus proche du point, parmi les
/// observations récentes (moins de 7 jours).
pub async fn nearest_snow_observation(
    conn: &PgPool,
    lng: f64,
    lat: f64,
) -> Option<SnowObservation> {
    match sqlx::query_as::<_, SnowObservation>(
        r#"
        SELECT
            source,
            station_name,
            depth_cm,
            measured_at,
            ST_Distance(
                geom::geography,
                ST_SetSRID(ST_MakePoint($1, $2), 4326)::geography
            ) AS distance_m
        FROM snow_observation
        WHERE measured_at >= now() - interval '7 days'
        ORDER BY ST_Distance(
            geom::geography,
            ST_SetSRID(ST_MakePoint($1, $2), 4326)::geography
        )
        LIMIT 1
        "#,
    )
    .bind(lng)
    .bind(lat)
    .fetch_optional(conn)
    .await
    {
        Ok(observation) => observation,
        Err(error) => {
            eprintln!("Error getting nearest snow observation: {}", error);
            None
        }
    }
}
