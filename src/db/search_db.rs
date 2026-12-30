use sqlx::Postgres;

use crate::utils::categories::category_filters;

#[derive(sqlx::FromRow, Debug)]
pub struct SearchResultDB {
    pub name: String,
    pub lng: f64,
    pub lat: f64,
}

pub async fn get(
    request: &String,
    lng: &f64,
    lat: &f64,
    conn: &sqlx::Pool<Postgres>,
) -> Vec<SearchResultDB> {
    let category_filters = category_filters(request);
    let mut name_match = String::from("nq.tsvector @@ p.query");
    for index in 0..category_filters.len() {
        // $1 = requête, $2 = lng, $3 = lat, les filtres commencent à $4.
        name_match.push_str(&format!(" OR nq.tags @> ${}::jsonb", index + 4));
    }

    let sql = format!(
        r#"WITH params AS MATERIALIZED (
                SELECT
                    prefix_tsquery($1) AS query,
                    ST_Transform(ST_SetSRID(ST_MakePoint($2, $3), 4326), 3857) AS point
            ),
            address_candidates AS (
                SELECT DISTINCT ON (ar.city, ar.street)
                    ar.street || ', ' || ar.city AS name,
                    CASE
                        WHEN ST_GeometryType(ar.geom) = 'ST_Point' THEN ar.geom
                        ELSE ST_PointN(ar.geom, 1)
                    END AS geom
                FROM address_range ar, params p
                WHERE ar.tsvector @@ p.query
                ORDER BY ar.city, ar.street, ar.geom <-> p.point
            ),
            name_candidates AS (
                SELECT
                    nq.name || ' ' || coalesce(nq.tags::JSONB->>'addr:street', '') || ' ' || coalesce(nq.tags::JSONB->>'addr:city', '') AS name,
                    nq.geom
                FROM name_query nq, params p
                WHERE {}
            ),
            dedup AS (
                SELECT DISTINCT ON (c.name) c.name, c.geom
                FROM (
                    SELECT name, geom FROM address_candidates
                    UNION ALL
                    SELECT name, geom FROM name_candidates
                ) c, params p
                WHERE c.name IS NOT NULL
                ORDER BY c.name, c.geom <-> p.point
            )
            SELECT
                d.name,
                ST_X(ST_Transform(d.geom, 4326)) AS lng,
                ST_Y(ST_Transform(d.geom, 4326)) AS lat
            FROM dedup d, params p
            ORDER BY d.geom <-> p.point
            LIMIT 20;"#,
        name_match
    );

    let mut query = sqlx::query_as::<_, SearchResultDB>(&sql)
        .bind(request)
        .bind(lng)
        .bind(lat);
    for (key, value) in category_filters {
        let filter = serde_json::json!({ key: value }).to_string();
        query = query.bind(filter);
    }

    match query.fetch_all(conn).await {
        Ok(ar) => ar,
        Err(e) => {
            eprintln!("Error getting SearchResultDB: {}", e);
            Vec::new()
        }
    }
}

pub async fn get_with_adress(
    number: &i64,
    request: &String,
    lng: &f64,
    lat: &f64,
    conn: &sqlx::Pool<Postgres>,
) -> Vec<SearchResultDB> {
    let odd_even = if number % 2 == 0 { "even" } else { "odd" };
    match sqlx::query_as(
        r#"WITH params AS MATERIALIZED (
                SELECT
                    prefix_tsquery($1) AS query,
                    ST_Transform(ST_SetSRID(ST_MakePoint($4, $5), 4326), 3857) AS point
            ),
            address_nodes AS (
                SELECT
                    $2 || ' ' || an.street || ', ' || coalesce(an.city, '') AS name,
                    an.geom AS geom
                FROM address_node an, params p
                WHERE to_tsvector(
                        'simple',
                        immutable_unaccent(coalesce(an.street, '') || ' ' || coalesce(an.city, ''))
                    ) @@ p.query
                  AND an.housenumber = $2
            ),
            address_ranges AS (
                SELECT
                    $2 || ' ' || ar.street || ', ' || coalesce(ar.city, '') AS name,
                    st_centroid(ar.geom) AS geom
                FROM address_range ar, params p
                WHERE ar.tsvector @@ p.query
                  AND (
                      (ar.start <= $2 AND ar."end" >= $2)
                      OR (ar.start >= $2 AND ar."end" <= $2)
                  )
                  AND (ar.odd_even = $3 OR ar.odd_even IN ('all', 'even; odd'))
            ),
            dedup AS (
                SELECT DISTINCT ON (c.name) c.name, c.geom
                FROM (
                    SELECT name, geom FROM address_nodes
                    UNION ALL
                    SELECT name, geom FROM address_ranges
                ) c, params p
                WHERE c.name IS NOT NULL
                ORDER BY c.name, c.geom <-> p.point
            )
            SELECT
                d.name,
                ST_X(ST_Transform(d.geom, 4326)) AS lng,
                ST_Y(ST_Transform(d.geom, 4326)) AS lat
            FROM dedup d, params p
            ORDER BY d.geom <-> p.point
            LIMIT 20;"#,
    )
    .bind(request)
    .bind(number)
    .bind(odd_even)
    .bind(lng)
    .bind(lat)
    .fetch_all(conn)
    .await
    {
        Ok(ar) => ar,
        Err(e) => {
            eprintln!("Error getting SearchResultDB 2: {}", e);
            Vec::new()
        }
    }
}

/// Informations brutes sur le point nommé le plus proche du clic.
/// `tags` contient le JSON OSM sérialisé (NULL pour une adresse).
#[derive(sqlx::FromRow, Debug)]
pub struct PointInfoDB {
    pub name: String,
    pub tags: Option<String>,
}

/// Trouve le point nommé le plus proche du clic, avec ses tags OSM.
///
/// On cherche d'abord dans les noms OSM (lieux, commerces, équipements, rues)
/// puis dans les adresses, comme pour le nom affiché dans le panneau.
pub async fn get_point_info(
    lng: &f64,
    lat: &f64,
    conn: &sqlx::Pool<Postgres>,
) -> Option<PointInfoDB> {
    match sqlx::query_as(
        r#"SELECT name, tags FROM (
                SELECT
                    concat_ws(', ', NULLIF(btrim(street), ''), NULLIF(btrim(city), '')) AS name,
                    NULL::text AS tags,
                    geom
                FROM address_range
                WHERE ST_DWithin(
                    geom,
                    ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857),
                    1000
                )
                UNION ALL
                SELECT
                    nq.name,
                    nq.tags::text AS tags,
                    nq.geom
                FROM name_query nq
                WHERE nq.name IS NOT NULL
                  AND btrim(nq.name) <> ''
                  AND ST_DWithin(
                      nq.geom,
                      ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857),
                      1000
                  )
            ) t
            WHERE name IS NOT NULL AND btrim(name) <> ''
            ORDER BY geom <-> ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
            LIMIT 1"#,
    )
    .bind(lng)
    .bind(lat)
    .fetch_optional(conn)
    .await
    {
        Ok(point) => point,
        Err(e) => {
            eprintln!("Error getting point info: {}", e);
            None
        }
    }
}
