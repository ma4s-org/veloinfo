use serde_json::{json, Value};
use sqlx::postgres::Postgres;
use std::time::Duration;

use super::road_work_import::{
    local_today, millis_to_date, replace_polygon_road_works, to_time_date,
};

// Couche « Gestion des entraves - Surfaces » du GéoHub de Longueuil.
const QUERY_URL: &str = "https://geomatique.longueuil.quebec/public/rest/services/Communication/Gestion_des_entraves_Diffusion/FeatureServer/1/query";

const SOURCE: &str = "longueuil";

/// Classe une entrave de Longueuil selon son effet sur les trajets à vélo.
///
/// `REPERCUSSIONS_ENTRAVE` est une liste séparée par des virgules. On retient
/// l'impact le plus fort pour un cycliste.
fn longueuil_impact(properties: &Value) -> &'static str {
    let raw = match properties
        .get("REPERCUSSIONS_ENTRAVE")
        .and_then(Value::as_str)
    {
        Some(raw) if !raw.trim().is_empty() => raw,
        _ => return "unknown",
    };
    let values: Vec<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();

    if values.contains(&"Trottoirs_Liens_Cyclable_Inacces") {
        return "bike_path";
    }
    if values.contains(&"Fermeture_Complete") {
        return "blocked";
    }
    if values.contains(&"Circ_Deviee_Alternance") {
        return "traffic";
    }
    if values.contains(&"Autre") || values.contains(&"Sentier_Ferme") {
        return "unknown";
    }
    if values.contains(&"Retrait_Temporaire_Stationnement") {
        return "parking";
    }
    if values.is_empty() {
        return "unknown";
    }
    if values.iter().all(|value| {
        matches!(
            *value,
            "Aucune"
                | "Aire_Jeux_Ferme"
                | "Terrains_Sportifs_Ferme"
                | "Batiment_Ferme"
                | "Jeux_Eau_Ferme"
        )
    }) {
        return "other";
    }

    "unknown"
}

/// Télécharge les zones d'entraves en cours de Longueuil, les découpe sur le
/// réseau routier OSM et remplace les travaux précédemment importés.
pub async fn fetch_longueuil_data(conn: &sqlx::Pool<Postgres>) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
    {
        Ok(client) => client,
        Err(e) => {
            println!("Error building longueuil http client: {}", e);
            return;
        }
    };

    let query_url = match reqwest::Url::parse_with_params(
        QUERY_URL,
        &[
            ("where", "DATE_FIN >= CURRENT_TIMESTAMP"),
            ("outFields", "*"),
            ("returnGeometry", "true"),
            ("f", "geojson"),
        ],
    ) {
        Ok(url) => url,
        Err(e) => {
            println!("Error building longueuil query url: {}", e);
            return;
        }
    };

    let response = match client.get(query_url.clone()).send().await {
        Ok(response) => response,
        Err(e) => {
            println!("Error fetching longueuil: {}", e);
            return;
        }
    };

    let body: Value = if response.status().is_success() {
        match response.json().await {
            Ok(body) => body,
            Err(e) => {
                println!("Error parsing longueuil json: {}", e);
                return;
            }
        }
    } else {
        // Le service de Longueuil est derrière un challenge Cloudflare qui
        // renvoie 403 aux requêtes HTTP simples. On retente avec Chromium
        // headless, qui exécute le challenge comme un navigateur.
        println!(
            "Request to longueuil failed with status {}; retrying with headless browser",
            response.status()
        );
        match crate::activity_pub::map_image::fetch_text_with_headless(query_url.as_str()).await {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(body) => body,
                Err(e) => {
                    println!("Error parsing longueuil json from headless browser: {}", e);
                    return;
                }
            },
            Err(e) => {
                println!("Headless request to longueuil failed: {:#}", e);
                return;
            }
        }
    };

    let raw_features = match body.get("features").and_then(Value::as_array) {
        Some(features) => features,
        None => {
            println!("Unexpected longueuil json: expected a FeatureCollection");
            return;
        }
    };

    let today = local_today();
    let today_sql = match to_time_date(today) {
        Some(date) => date,
        None => {
            println!("Error converting today's date for longueuil");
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
            properties.get("DATE_DEBUT").and_then(millis_to_date),
            properties.get("DATE_FIN").and_then(millis_to_date),
        ) else {
            skipped += 1;
            continue;
        };

        if start > today || end < today {
            skipped += 1;
            continue;
        }

        let geometry = match feature.get("geometry").cloned() {
            Some(geometry)
                if matches!(
                    geometry.get("type").and_then(Value::as_str),
                    Some("Polygon" | "MultiPolygon")
                ) =>
            {
                geometry
            }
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
                "veloinfo_impact": longueuil_impact(properties),
            },
        }));
    }

    if features.is_empty() {
        println!("No current road works from longueuil; keeping previous import");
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
            "Done fetching longueuil data ({} current zones, {} skipped)",
            works_count, skipped
        ),
        None => println!("Error replacing longueuil road works"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classe_le_stationnement_seul_comme_non_pertinent() {
        let properties = json!({
            "REPERCUSSIONS_ENTRAVE": "Retrait_Temporaire_Stationnement",
        });

        assert_eq!(longueuil_impact(&properties), "parking");
    }

    #[test]
    fn classe_un_lien_cyclable_comme_piste() {
        let properties = json!({
            "REPERCUSSIONS_ENTRAVE": "Trottoirs_Liens_Cyclable_Inacces",
        });

        assert_eq!(longueuil_impact(&properties), "bike_path");
    }

    #[test]
    fn classe_une_circulation_deviee_comme_trafic() {
        let properties = json!({
            "REPERCUSSIONS_ENTRAVE": "Circ_Deviee_Alternance",
        });

        assert_eq!(longueuil_impact(&properties), "traffic");
    }

    #[test]
    fn classe_une_fermeture_comme_bloquee() {
        let properties = json!({
            "REPERCUSSIONS_ENTRAVE": "Fermeture_Complete,Circ_Deviee_Alternance",
        });

        assert_eq!(longueuil_impact(&properties), "blocked");
    }

    #[test]
    fn classe_aucune_repercussion_comme_autre() {
        let properties = json!({"REPERCUSSIONS_ENTRAVE": "Aucune"});

        assert_eq!(longueuil_impact(&properties), "other");
    }

    #[test]
    fn garde_inconnu_si_la_repercussion_manque() {
        assert_eq!(longueuil_impact(&json!({})), "unknown");
    }

    #[test]
    fn garde_inconnu_si_une_autre_repercussion_est_presente() {
        let properties = json!({
            "REPERCUSSIONS_ENTRAVE": "Retrait_Temporaire_Stationnement,Autre",
        });

        assert_eq!(longueuil_impact(&properties), "unknown");
    }

    #[test]
    fn garde_inconnu_pour_un_sentier_ferme() {
        let properties = json!({"REPERCUSSIONS_ENTRAVE": "Sentier_Ferme"});

        assert_eq!(longueuil_impact(&properties), "unknown");
    }
}
