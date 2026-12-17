use chrono::{DateTime, NaiveDate};
use chrono_tz::America::Montreal;
use serde_json::{json, Value};
use sqlx::postgres::Postgres;
use std::time::Duration;

use super::road_work_import::{
    local_today, replace_polygon_road_works, to_time_date,
};

// Carte des entraves et travaux de la Ville de Montréal :
// https://services.montreal.ca/cartes/entraves
//
// Le WFS public expose la couche `entraves-polygonales` en GeoJSON. Une seule
// requête remplace l'ancien parcours de 27 000 tuiles vectorielles à z17.
const WFS_URL: &str = "https://api.montreal.ca/api/it-platforms/geomatic/wfs-maps/montreal/ows?service=WFS&version=1.0.0&request=GetFeature&typeName=montreal:entraves-polygonales&outputFormat=application/json";

const SOURCE: &str = "montreal";

fn montreal_date(value: &Value) -> Option<NaiveDate> {
    let value = value.as_str()?;
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|datetime| datetime.with_timezone(&Montreal).date_naive())
}

/// Vrai si un sous-impact (`sidewalk`, `bikePath`, ...) n'est pas `noImpact`.
fn is_blocked(value: Option<&Value>) -> bool {
    value
        .and_then(|value| value.get("blockedType"))
        .and_then(Value::as_str)
        .map(|blocked| blocked != "noImpact")
        .unwrap_or(false)
}

/// Classe un tronçon d'un permis montréalais.
///
/// L'ordre reflète ce qui compte pour un cycliste : une piste cyclable fermée
/// prime sur une rue fermée, qui prime sur une voie de circulation, etc.
fn section_impact(section: &Value) -> &'static str {
    if is_blocked(section.get("bikePath")) {
        return "bike_path";
    }

    match section.get("streetImpactType").and_then(Value::as_str) {
        Some("blocked") => return "blocked",
        Some("trafficLane") | Some("trafficLaneAndParkingLane") => return "traffic",
        _ => {}
    }

    if is_blocked(section.get("sidewalk")) || is_blocked(section.get("backSidewalk")) {
        return "sidewalk";
    }

    if section.get("streetImpactType").and_then(Value::as_str) == Some("parkingLane") {
        return "parking";
    }

    "other"
}

fn impact_priority(impact: &str) -> u8 {
    match impact {
        "bike_path" => 5,
        "blocked" => 4,
        "traffic" => 3,
        "sidewalk" => 2,
        "parking" => 1,
        _ => 0,
    }
}

/// Vrai si un champ `...BlockedType` de Montréal indique une entrave.
///
/// Contrairement aux sous-impacts de tronçon, ces champs sont de simples
/// chaînes (`blocked`, `closed`, `obstructed`, `noImpact`, ...).
fn string_is_blocked(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|blocked| !blocked.is_empty() && blocked != "noImpact")
}

/// Renvoie l'impact global du permis et le détail par tronçon de rue.
///
/// Le détail sert à l'import SQL pour rattacher chaque ligne OSM à l'impact du
/// tronçon correspondant. Si la source ne fournit pas le champ, on renvoie
/// `unknown` pour ne pas masquer le travail.
///
/// Certains permis ne concernent ni rue ni trottoir : ils ferment un parc ou
/// une ruelle. Ils n'ont alors aucun tronçon dans
/// `occupancyImpactImpactsOfSection`, mais leur géométrie peut couvrir une
/// piste cyclable (par exemple la piste du parc linéaire Boulevard Ville-Marie).
fn montreal_impacts(properties: &Value) -> (String, Vec<Value>) {
    let sections = properties
        .get("occupancyImpactImpactsOfSection")
        .and_then(|value| match value {
            Value::String(raw) => serde_json::from_str::<Vec<Value>>(raw).ok(),
            Value::Array(values) => Some(values.clone()),
            _ => None,
        });

    let area_blocked = string_is_blocked(properties.get("occupancyImpactParkImpactBlockedType"))
        || string_is_blocked(properties.get("occupancyImpactAlleyBlockedType"));

    if sections.is_none() && !area_blocked {
        return ("unknown".to_string(), Vec::new());
    }

    let mut summary = if area_blocked {
        "blocked".to_string()
    } else {
        "other".to_string()
    };
    let mut details = Vec::new();

    for section in sections.as_deref().unwrap_or(&[]) {
        let impact = section_impact(section);
        if impact == "other" {
            continue;
        }

        if impact_priority(impact) > impact_priority(&summary) {
            summary = impact.to_string();
        }

        let name = section
            .pointer("/spatialAnalysis/name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let short = section
            .pointer("/spatialAnalysis/shortName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();

        if !name.is_empty() || !short.is_empty() {
            details.push(json!({
                "name": name,
                "short": short,
                "impact": impact,
            }));
        }
    }

    (summary, details)
}

/// Télécharge les zones de travaux en cours de la Ville de Montréal, les
/// découpe sur le réseau routier OSM et remplace les travaux précédemment
/// importés pour cette source.
pub async fn fetch_montreal_data(conn: &sqlx::Pool<Postgres>) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
    {
        Ok(client) => client,
        Err(e) => {
            println!("Error building montreal http client: {}", e);
            return;
        }
    };

    let response = match client.get(WFS_URL).send().await {
        Ok(response) => response,
        Err(e) => {
            println!("Error fetching montreal WFS: {}", e);
            return;
        }
    };

    if !response.status().is_success() {
        println!(
            "Request to montreal WFS failed with status {}",
            response.status()
        );
        return;
    }

    let body: Value = match response.json().await {
        Ok(body) => body,
        Err(e) => {
            println!("Error parsing json from montreal WFS: {}", e);
            return;
        }
    };

    let raw_features = match body.get("features").and_then(Value::as_array) {
        Some(features) => features,
        None => {
            println!("Unexpected json from montreal WFS: expected a FeatureCollection");
            return;
        }
    };

    let today = local_today();
    let today_sql = match to_time_date(today) {
        Some(date) => date,
        None => {
            println!("Error converting today's date for montreal");
            return;
        }
    };

    let mut features = Vec::new();
    let mut skipped = 0usize;

    for feature in raw_features {
        let properties = match feature.get("properties") {
            Some(properties) => properties,
            None => continue,
        };

        let (Some(start), Some(end)) = (
            properties.get("durationStartDate").and_then(montreal_date),
            properties.get("durationEndDate").and_then(montreal_date),
        ) else {
            skipped += 1;
            continue;
        };

        if start > today || end < today {
            skipped += 1;
            continue;
        }

        let geometry = match feature.get("geometry").cloned() {
            Some(geometry) if !geometry.is_null() => geometry,
            _ => {
                skipped += 1;
                continue;
            }
        };

        let (impact, impacts) = montreal_impacts(properties);

        features.push(json!({
            "type": "Feature",
            "geometry": geometry,
            "properties": {
                "veloinfo_start_date": start.format("%Y-%m-%d").to_string(),
                "veloinfo_end_date": end.format("%Y-%m-%d").to_string(),
                "veloinfo_impact": impact,
                "veloinfo_impacts": impacts,
            },
        }));
    }

    if features.is_empty() {
        println!("No current road works from montreal; keeping previous import");
        super::import_status::mark_success(SOURCE);
        return;
    }

    let works_count = features.len();
    let works_json = json!({
        "type": "FeatureCollection",
        "features": features,
    })
    .to_string();

    match replace_polygon_road_works(conn, SOURCE, &works_json, today_sql).await {
        Some(_) => println!(
            "Done fetching montreal data ({} current zones, {} skipped)",
            works_count, skipped
        ),
        None => println!("Error replacing montreal road works"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convertit_une_date_wfs_en_date_locale() {
        assert_eq!(
            montreal_date(&json!("2026-04-24T04:00:00Z")),
            NaiveDate::from_ymd_opt(2026, 4, 24)
        );
    }

    #[test]
    fn ignore_une_date_invalide() {
        assert_eq!(montreal_date(&json!("pas une date")), None);
        assert_eq!(montreal_date(&json!(null)), None);
    }

    #[test]
    fn classe_les_impacts_par_troncon() {
        let sections = json!([
            {
                "streetImpactType": "parkingLane",
                "sidewalk": {"blockedType": "noImpact"},
                "backSidewalk": {"blockedType": "noImpact"},
                "bikePath": {"blockedType": "noImpact"},
                "spatialAnalysis": {"name": "rue Atateken", "shortName": "Atateken"}
            },
            {
                "streetImpactType": "noImpact",
                "sidewalk": {"blockedType": "obstructed"},
                "backSidewalk": {"blockedType": "noImpact"},
                "bikePath": {"blockedType": "noImpact"},
                "spatialAnalysis": {"name": "rue Ontario Est", "shortName": "Ontario"}
            }
        ]);
        let properties = json!({
            "occupancyImpactImpactsOfSection": sections.to_string(),
        });

        let (summary, details) = montreal_impacts(&properties);

        assert_eq!(summary, "sidewalk");
        assert_eq!(details.len(), 2);
        assert_eq!(details[0]["impact"], "parking");
        assert_eq!(details[1]["impact"], "sidewalk");
    }

    #[test]
    fn une_piste_cyclable_fermee_prime_sur_la_voie() {
        let section = json!({
            "streetImpactType": "trafficLane",
            "sidewalk": {"blockedType": "noImpact"},
            "bikePath": {"blockedType": "closed"}
        });

        assert_eq!(section_impact(&section), "bike_path");
    }

    #[test]
    fn classe_une_voie_de_circulation() {
        let section = json!({
            "streetImpactType": "trafficLaneAndParkingLane",
            "sidewalk": {"blockedType": "noImpact"},
            "bikePath": {"blockedType": "noImpact"}
        });

        assert_eq!(section_impact(&section), "traffic");
    }

    #[test]
    fn impact_inconnu_si_le_champ_manque() {
        let (summary, details) = montreal_impacts(&json!({}));

        assert_eq!(summary, "unknown");
        assert!(details.is_empty());
    }

    #[test]
    fn fermeture_de_parc_sans_troncon_est_bloquante() {
        let properties = json!({
            "occupancyImpactImpactsOfSection": "[]",
            "occupancyImpactParkImpactBlockedType": "closed",
            "affectedArea": "[\"park\"]"
        });

        let (summary, details) = montreal_impacts(&properties);

        assert_eq!(summary, "blocked");
        assert!(details.is_empty());
    }

    #[test]
    fn fermeture_de_ruelle_sans_troncon_est_bloquante() {
        let properties = json!({
            "occupancyImpactImpactsOfSection": "[]",
            "occupancyImpactAlleyBlockedType": "blocked"
        });

        let (summary, details) = montreal_impacts(&properties);

        assert_eq!(summary, "blocked");
        assert!(details.is_empty());
    }

    #[test]
    fn un_parc_non_touche_ne_masque_pas_un_troncon() {
        let properties = json!({
            "occupancyImpactImpactsOfSection": "[]",
            "occupancyImpactParkImpactBlockedType": "noImpact"
        });

        let (summary, _) = montreal_impacts(&properties);

        assert_eq!(summary, "other");
    }
}
