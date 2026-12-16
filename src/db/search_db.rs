use sqlx::Postgres;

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
    match sqlx::query_as(
            r#"SELECT name, lng, lat FROM (
                    SELECT DISTINCT ON (name) name, lng, lat, geom FROM (
                        SELECT
                            street || ', ' || city as name,
                            CASE
                                WHEN ST_GeometryType(geom) = 'ST_Point' THEN ST_X(ST_Transform(geom, 4326))
                                ELSE ST_X(ST_Transform(ST_PointN(geom, 1), 4326))
                            END as lng,
                            CASE
                                WHEN ST_GeometryType(geom) = 'ST_Point' THEN ST_Y(ST_Transform(geom, 4326))
                                ELSE ST_Y(ST_Transform(ST_PointN(geom, 1), 4326))
                            END as lat,
                            geom,
                            ROW_NUMBER() OVER(PARTITION BY city, street ORDER BY ar.geom<-> ST_Transform(ST_SetSRID(ST_MakePoint($2, $3), 4326), 3857)) AS rn
                        FROM address_range ar
                        WHERE tsvector  @@ (plainto_tsquery('simple', unaccent($1))::text || ':*')::tsquery
                    union
                        select
                            name || ' ' || coalesce(tags::JSONB->>'addr:street', '') || ' ' || coalesce(tags::JSONB->>'addr:city', '') as name,
                            ST_X(ST_Transform(geom, 4326)) as lng,
                            ST_Y(ST_Transform(geom, 4326)) as lat,
                            geom,
                            1 as rn
                        from name_query
                        where tsvector  @@ (plainto_tsquery('simple', unaccent($1))::text || ':*')::tsquery
                    ) t WHERE rn = 1 and name is not null
                    ORDER BY name
            ) result
            order by geom <-> ST_Transform(ST_SetSRID(ST_MakePoint($2, $3), 4326), 3857)
            limit 20;
           "#,
        )
        .bind(request)
        .bind(lng)
        .bind(lat)
        .fetch_all(conn)
        .await
        {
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
    let r = match sqlx::query_as(
        r#"select * 
            from (
                select distinct on (name)
                    name, lng, lat, geom
                from (
                    select
                        $2 || ' ' || street || ', ' || COALESCE(city,'') as name,
                        ST_X(ST_Transform(geom, 4326)) as lng,
                        ST_Y(ST_Transform(geom, 4326)) as lat,
                        geom
                    from address_node an
                    where to_tsvector('simple', unaccent(coalesce(street, '') || ' ' || coalesce(city, ''))) @@ (plainto_tsquery('simple', unaccent($1))::text || ':*')::tsquery
                        and housenumber = $2
                    union
                    select
                        $2 || ' ' || street || ', ' || COALESCE(city,'') as name,
                        CASE
                            WHEN ST_GeometryType(geom) = 'ST_Point' THEN ST_X(ST_Transform(st_centroid(geom), 4326))
                            ELSE ST_X(ST_Transform(st_centroid(geom), 4326))
                        END as lng,
                        CASE
                            WHEN ST_GeometryType(geom) = 'ST_Point' THEN ST_Y(ST_Transform(st_centroid(geom), 4326))
                            ELSE ST_Y(ST_Transform(st_centroid(geom), 4326))
                        END as lat,
                        st_centroid(geom) as geom
                    from address_range ar 
                    where tsvector @@ (plainto_tsquery('simple', unaccent($1))::text || ':*')::tsquery
                        and (start <= $2 and "end" >= $2 or start >= $2 and "end" <= $2)
                        and odd_even = $3
                ) combined
            ) t
            order by
            geom<-> ST_Transform(ST_SetSRID(ST_MakePoint($4, $5), 4326), 3857)"#,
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
    };
    println!("get_with_adress: {:?}", r);
    r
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
