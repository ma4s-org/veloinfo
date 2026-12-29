use crate::VeloinfoState;
use axum::{
    extract::{Query, State},
    Json,
};
use chrono::NaiveDate;
use serde::Serialize;
use serde_json::{json, Value};

/// Détail d'un travail affiché dans le panneau ouvert au clic sur la carte.
#[derive(Debug, Serialize)]
struct RoadWorkDetail {
    source: String,
    source_name: &'static str,
    impact: String,
    kind: String,
    start_date: Option<String>,
    end_date: Option<String>,
    street: Option<String>,
}

#[derive(sqlx::FromRow)]
struct RoadWorkRow {
    source: String,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    impact: String,
    kind: String,
    street: Option<String>,
}

/// Nom lisible d'une source de travaux.
fn source_name(source: &str) -> &'static str {
    match source {
        "montreal" => "Ville de Montréal",
        "westmount" => "Ville de Westmount",
        "quebec" => "Ville de Québec",
        "laval" => "Ville de Laval",
        "levis" => "Ville de Lévis",
        "dorval" => "Cité de Dorval",
        "hampstead" => "Ville de Hampstead",
        "mont-royal" => "Ville de Mont-Royal",
        "ddo" => "Ville de Dollard-des-Ormeaux",
        "gatineau" => "Ville de Gatineau",
        "sherbrooke" => "Ville de Sherbrooke",
        "longueuil" => "Ville de Longueuil",
        "trois-rivieres" => "Ville de Trois-Rivières",
        "saguenay" => "Ville de Saguenay",
        "repentigny" => "Ville de Repentigny",
        "drummondville" => "Ville de Drummondville",
        "ottawa" => "Ville d'Ottawa",
        _ => "Municipalité",
    }
}

/// Retourne les travaux correspondant aux identifiants des tuiles cliquées,
/// avec le nom de la rue quand il peut être déduit du réseau OpenStreetMap.
///
/// La requête reprend les impacts affichés sur la carte : les travaux qui ne
/// touchent que le stationnement ou un trottoir restent masqués.
const ROAD_WORK_DETAILS_SQL: &str = r#"
SELECT
    w.source,
    w.start_date,
    w.end_date,
    w.impact,
    w.kind,
    w.street
FROM (
    SELECT
        rw.source,
        rw.start_date,
        rw.end_date,
        rw.impact,
        CASE
            WHEN ST_GeometryType(rw.geom) LIKE '%Polygon' THEN 'zone'
            WHEN ST_GeometryType(rw.geom) LIKE '%Point' THEN 'point'
            ELSE 'segment'
        END AS kind,
        street.name AS street
    FROM road_work AS rw
    LEFT JOIN LATERAL (
        SELECT candidate.name
        FROM (
            (
                SELECT t.name, t.geom
                FROM transportation AS t
                WHERE t.name IS NOT NULL
                  AND btrim(t.name) <> ''
                ORDER BY t.geom <-> rw.geom
                LIMIT 1
            )
            UNION ALL
            (
                SELECT aw.name, aw.geom
                FROM all_way AS aw
                WHERE aw.name IS NOT NULL
                  AND btrim(aw.name) <> ''
                ORDER BY aw.geom <-> rw.geom
                LIMIT 1
            )
        ) AS candidate
        ORDER BY candidate.geom <-> rw.geom
        LIMIT 1
    ) AS street ON true
    WHERE rw.id = ANY($1)
      AND rw.impact IN ('traffic', 'bike_path', 'blocked', 'unknown')
) AS w
GROUP BY
    w.source,
    w.start_date,
    w.end_date,
    w.impact,
    w.kind,
    w.street
ORDER BY
    CASE w.impact
        WHEN 'bike_path' THEN 5
        WHEN 'blocked' THEN 4
        WHEN 'traffic' THEN 3
        ELSE 0
    END DESC,
    w.start_date NULLS LAST,
    w.street NULLS LAST
LIMIT 30
"#;

pub async fn road_work_details(
    Query(params): Query<std::collections::HashMap<String, String>>,
    State(state): State<VeloinfoState>,
) -> Json<Value> {
    let ids: Vec<i32> = params
        .get("ids")
        .map(|raw| {
            raw.split(',')
                .filter_map(|id| id.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default();

    if ids.is_empty() {
        return Json(json!({ "works": [] }));
    }

    let rows = match sqlx::query_as::<_, RoadWorkRow>(ROAD_WORK_DETAILS_SQL)
        .bind(&ids)
        .fetch_all(&state.conn)
        .await
    {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("Error getting road work details: {}", e);
            Vec::new()
        }
    };

    let works: Vec<RoadWorkDetail> = rows
        .into_iter()
        .map(|row| RoadWorkDetail {
            source_name: source_name(&row.source),
            source: row.source,
            impact: row.impact,
            kind: row.kind,
            start_date: row.start_date.map(|date| date.format("%Y-%m-%d").to_string()),
            end_date: row.end_date.map(|date| date.format("%Y-%m-%d").to_string()),
            street: row.street,
        })
        .collect();

    Json(json!({ "works": works }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomme_les_sources_connues() {
        assert_eq!(source_name("montreal"), "Ville de Montréal");
        assert_eq!(source_name("trois-rivieres"), "Ville de Trois-Rivières");
        assert_eq!(source_name("inconnue"), "Municipalité");
    }
}
