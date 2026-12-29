use chrono::{DateTime, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};
use sqlx::postgres::Postgres;
use std::time::Duration;

use super::road_work_import::{local_today, replace_raw_road_works, to_time_date};

// Carte de la circulation de la Ville d'Ottawa. Les événements de construction
// sont publiés en JSON, avec leur géométrie GeoJSON déjà alignée sur le réseau.
const EVENTS_URL: &str = "https://traffic.ottawa.ca/map/service/events?accept-language=fr&version=v2";

const SOURCE: &str = "ottawa";

/// Classe un événement de construction d'Ottawa selon son effet sur les
/// déplacements à vélo.
///
/// `closureType` décrit l'élément fermé ; `impacted_groups` est un masque de
/// modes touchés (1 voitures, 2 piétons, 4 vélos, 8 transport en commun,
/// 16 camions). Ce dernier est absent de la plupart des événements.
fn ottawa_impact(event: &Value) -> &'static str {
    let closure = event
        .get("closureType")
        .and_then(Value::as_str)
        .unwrap_or("");
    let bike_impacted = event
        .get("impacted_groups")
        .and_then(Value::as_i64)
        .map(|groups| groups & 4 != 0);

    match closure {
        "BIKE_LANE_CLOSED" => "bike_path",
        "ROAD_CLOSED" => "blocked",
        "SIDEWALK_CLOSED" => "sidewalk",
        "BUS_LANE_CLOSED" => {
            if bike_impacted == Some(true) {
                "traffic"
            } else {
                "other"
            }
        }
        "LANES_CLOSED" => {
            if bike_impacted == Some(false) {
                "other"
            } else {
                "traffic"
            }
        }
        "OTHER" => {
            if bike_impacted == Some(true) {
                "traffic"
            } else {
                "unknown"
            }
        }
        _ => "unknown",
    }
}

fn parse_date_text(text: &str) -> Option<NaiveDate> {
    if let Ok(datetime) = DateTime::parse_from_rfc3339(text) {
        return Some(datetime.date_naive());
    }

    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d"] {
        if let Ok(datetime) = NaiveDateTime::parse_from_str(text, format) {
            return Some(datetime.date());
        }
        if let Ok(date) = NaiveDate::parse_from_str(text, format) {
            return Some(date);
        }
    }

    None
}

fn parse_interval(interval: &Value) -> Option<(NaiveDate, NaiveDate)> {
    let start = parse_date_text(interval.get("startDateTime")?.as_str()?)?;
    let end = parse_date_text(interval.get("endDateTime")?.as_str()?)?;
    (start <= end).then_some((start, end))
}

/// Choisit le créneau couvrant la date du jour. Renvoie `Some(None)` si
/// l'événement n'a aucun créneau (travail actif sans date), `None` si tous ses
/// créneaux sont passés ou à venir.
fn current_interval(event: &Value, today: NaiveDate) -> Option<Option<(NaiveDate, NaiveDate)>> {
    let Some(schedule) = event.get("schedule").and_then(Value::as_array) else {
        return Some(None);
    };
    if schedule.is_empty() {
        return Some(None);
    }

    schedule
        .iter()
        .filter_map(parse_interval)
        .find(|(start, end)| *start <= today && today <= *end)
        .map(Some)
}

fn is_supported_geometry(geometry: &Value) -> bool {
    geometry
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| {
            ["point", "linestring", "multilinestring"]
                .iter()
                .any(|supported| kind.eq_ignore_ascii_case(supported))
        })
}

/// Télécharge les travaux de construction actifs d'Ottawa et remplace les
/// travaux précédemment importés pour cette source.
pub async fn fetch_ottawa_data(conn: &sqlx::Pool<Postgres>) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
    {
        Ok(client) => client,
        Err(e) => {
            println!("Error building ottawa http client: {}", e);
            return;
        }
    };

    let response = match client.get(EVENTS_URL).send().await {
        Ok(response) => response,
        Err(e) => {
            println!("Error fetching ottawa: {}", e);
            return;
        }
    };

    if !response.status().is_success() {
        println!(
            "Request to ottawa failed with status {}",
            response.status()
        );
        return;
    }

    let body: Value = match response.json().await {
        Ok(body) => body,
        Err(e) => {
            println!("Error parsing ottawa json: {}", e);
            return;
        }
    };

    let events = match body.get("events").and_then(Value::as_array) {
        Some(events) => events,
        None => {
            println!("Unexpected ottawa json: expected an events array");
            return;
        }
    };

    let today = local_today();
    let today_sql = match to_time_date(today) {
        Some(date) => date,
        None => {
            println!("Error converting today's date for ottawa");
            return;
        }
    };

    let mut features = Vec::new();
    let mut skipped = 0usize;

    for event in events {
        if event.get("eventType").and_then(Value::as_str) != Some("CONSTRUCTION")
            || event.get("status").and_then(Value::as_str) != Some("ACTIVE")
        {
            skipped += 1;
            continue;
        }

        let (start, end) = match current_interval(event, today) {
            Some(Some((start, end))) => (start, end),
            Some(None) => (today, today),
            None => {
                skipped += 1;
                continue;
            }
        };

        let geometry = match event.get("geodata").cloned() {
            Some(geometry) if is_supported_geometry(&geometry) => geometry,
            _ => {
                skipped += 1;
                continue;
            }
        };

        features.push(json!({
            "type": "Feature",
            "geometry": geometry,
            "properties": {
                "veloinfo_start_date": start.format("%Y-%m-%d").to_string(),
                "veloinfo_end_date": end.format("%Y-%m-%d").to_string(),
                "veloinfo_impact": ottawa_impact(event),
            },
        }));
    }

    if features.is_empty() {
        println!("No current road works from ottawa; keeping previous import");
        super::import_status::mark_success(SOURCE);
        return;
    }

    let works_count = features.len();
    let works_json = json!({
        "type": "FeatureCollection",
        "features": features,
    })
    .to_string();

    match replace_raw_road_works(conn, SOURCE, &works_json, today_sql).await {
        Some(inserted) => println!(
            "Done fetching ottawa data ({} road works from {} active events, {} skipped)",
            inserted, works_count, skipped
        ),
        None => println!("Error replacing ottawa road works"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classe_les_fermetures_et_entraves() {
        assert_eq!(
            ottawa_impact(&json!({"closureType": "BIKE_LANE_CLOSED"})),
            "bike_path"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "ROAD_CLOSED"})),
            "blocked"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "LANES_CLOSED"})),
            "traffic"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "SIDEWALK_CLOSED"})),
            "sidewalk"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "BUS_LANE_CLOSED"})),
            "other"
        );
        assert_eq!(ottawa_impact(&json!({"closureType": "OTHER"})), "unknown");
    }

    #[test]
    fn tient_compte_des_groupes_touches() {
        assert_eq!(
            ottawa_impact(&json!({"closureType": "LANES_CLOSED", "impacted_groups": 1})),
            "other"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "OTHER", "impacted_groups": 4})),
            "traffic"
        );
        assert_eq!(
            ottawa_impact(&json!({"closureType": "BUS_LANE_CLOSED", "impacted_groups": 6})),
            "traffic"
        );
    }

    #[test]
    fn choisit_le_creneau_en_cours() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let event = json!({
            "schedule": [
                {"startDateTime": "2026-03-25T07:00", "endDateTime": "2026-12-31T17:00"},
                {"startDateTime": "2027-01-04T21:00", "endDateTime": "2027-01-08T06:00"}
            ]
        });

        assert_eq!(
            current_interval(&event, today),
            Some(Some((
                NaiveDate::from_ymd_opt(2026, 3, 25).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
            )))
        );
    }

    #[test]
    fn ignore_les_creneaux_futurs() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let event = json!({
            "schedule": [
                {"startDateTime": "2027-01-04T21:00", "endDateTime": "2027-01-08T06:00"}
            ]
        });

        assert_eq!(current_interval(&event, today), None);
    }

    #[test]
    fn accepte_les_types_de_geometrie_sans_casse() {
        assert!(is_supported_geometry(&json!({"type": "POINT"})));
        assert!(is_supported_geometry(&json!({"type": "MULTILINESTRING"})));
        assert!(is_supported_geometry(&json!({"type": "LineString"})));
        assert!(!is_supported_geometry(&json!({"type": "POLYGON"})));
    }

    #[test]
    fn accepte_un_evenement_actif_sans_date() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();

        assert_eq!(current_interval(&json!({}), today), Some(None));
        assert_eq!(
            current_interval(&json!({"schedule": []}), today),
            Some(None)
        );
    }
}
