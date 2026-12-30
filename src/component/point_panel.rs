use crate::db::snow_analysis::{snow_analysis_available, snow_at_point, SnowPoint};
use crate::utils::categories::known_category;
use crate::utils::snow_on_ground::MIN_SNOW_DEPTH_CM;
use crate::{db::search_db, VeloinfoState};
use axum::{
    extract::{Path, State},
    Json,
};
use chrono::{DateTime, Datelike, Locale, Utc};
use chrono_tz::America::Montreal;
use geojson::JsonValue;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Serialize, PartialEq, Eq)]
struct PointDetail {
    icon: &'static str,
    label: &'static str,
    value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

/// Informations de neige au sol affichées dans un bloc distinct du panneau.
#[derive(Debug, Serialize, PartialEq, Eq)]
struct SnowPanelData {
    quantity: String,
    measured_at: String,
    source: String,
}

fn tag<'a>(tags: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        tags.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

fn humanize(value: &str) -> String {
    value.replace('_', " ")
}

fn category_for(tags: &Value) -> Option<String> {
    if let Some(amenity) = tag(tags, &["amenity"]) {
        if amenity == "bicycle_rental" {
            let is_bixi = tag(tags, &["network"])
                .map(|network| network.eq_ignore_ascii_case("bixi"))
                .unwrap_or(false);
            return Some(if is_bixi {
                "Station Bixi".to_string()
            } else {
                "Location de vélos".to_string()
            });
        }
    }

    let category_keys = [
        ("amenity", "Équipement"),
        ("shop", "Commerce"),
        ("tourism", "Tourisme"),
        ("leisure", "Loisirs"),
        ("natural", "Nature"),
        ("historic", "Patrimoine"),
        ("office", "Bureau"),
        ("healthcare", "Santé"),
        ("craft", "Artisanat"),
        ("place", "Lieu"),
        ("highway", "Voie"),
        ("railway", "Ferroviaire"),
        ("public_transport", "Transport"),
        ("landuse", "Occupation du sol"),
        ("man_made", "Ouvrage"),
        ("building", "Bâtiment"),
    ];

    for (key, fallback) in category_keys {
        if let Some(value) = tag(tags, &[key]) {
            if let Some(known) = known_category(key, value) {
                return Some(known.to_string());
            }
            return Some(format!("{} : {}", fallback, humanize(value)));
        }
    }

    None
}

fn access_label(value: &str) -> String {
    match value {
        "yes" | "public" => "Public".to_string(),
        "no" | "private" => "Privé".to_string(),
        "customers" => "Réservé aux clients".to_string(),
        "permissive" => "Accès toléré".to_string(),
        "destination" => "Accès riverain".to_string(),
        _ => humanize(value),
    }
}

fn wheelchair_label(value: &str) -> String {
    match value {
        "yes" => "Accessible".to_string(),
        "no" => "Non accessible".to_string(),
        "limited" => "Accès limité".to_string(),
        _ => humanize(value),
    }
}

fn bicycle_parking_label(value: &str) -> String {
    match value {
        "stands" => "Supports".to_string(),
        "wall_loops" => "Arceaux muraux".to_string(),
        "rack" => "Râtelier".to_string(),
        "bollard" => "Poteaux".to_string(),
        "lockers" => "Casiers".to_string(),
        "shed" => "Abri".to_string(),
        "streetpod" => "Pod de rue".to_string(),
        "informal" => "Informel".to_string(),
        "anchors" => "Ancrages".to_string(),
        _ => humanize(value),
    }
}

fn french_opening_hours(value: &str) -> String {
    fn translate_token(token: &str) -> &str {
        match token {
            "Mo" => "Lu",
            "Tu" => "Ma",
            "We" => "Me",
            "Th" => "Je",
            "Fr" => "Ve",
            "Su" => "Di",
            "PH" => "Férié",
            "SH" => "Vacances scolaires",
            "off" | "closed" => "fermé",
            "open" => "ouvert",
            "24/7" => "24 h/24, 7 j/7",
            _ => token,
        }
    }

    let mut result = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    let mut in_quotes = false;

    while let Some(c) = chars.next() {
        if c == '"' {
            in_quotes = !in_quotes;
            result.push(c);
        } else if in_quotes {
            result.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    result.push(next);
                }
            }
        } else if c.is_alphanumeric() || c == '_' || c == '/' {
            let mut token = String::new();
            token.push(c);
            while let Some(&next) = chars.peek() {
                if next.is_alphanumeric() || next == '_' || next == '/' {
                    token.push(next);
                    chars.next();
                } else {
                    break;
                }
            }
            result.push_str(translate_token(&token));
        } else {
            result.push(c);
        }
    }

    result
}

fn website_url(value: &str) -> Option<String> {
    let lower = value.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(value.to_string())
    } else if let Some(rest) = value.strip_prefix("//") {
        Some(format!("https://{}", rest))
    } else if value.contains('.') && !value.contains(char::is_whitespace) {
        Some(format!("https://{}", value))
    } else {
        None
    }
}

fn push_detail(
    details: &mut Vec<PointDetail>,
    icon: &'static str,
    label: &'static str,
    value: Option<String>,
    url: Option<String>,
) {
    if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
        details.push(PointDetail {
            icon,
            label,
            value,
            url,
        });
    }
}

fn details_for(tags: &Value) -> Vec<PointDetail> {
    let mut details = Vec::new();

    let mut address = [tag(tags, &["addr:housenumber"]), tag(tags, &["addr:street"])]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(city) = tag(tags, &["addr:city"]) {
        if !address.is_empty() {
            address.push_str(", ");
        }
        address.push_str(city);
    }
    if let Some(postcode) = tag(tags, &["addr:postcode"]) {
        if !address.is_empty() {
            address.push(' ');
        }
        address.push_str(postcode);
    }
    push_detail(
        &mut details,
        "📍",
        "Adresse",
        (!address.is_empty()).then_some(address),
        None,
    );

    push_detail(
        &mut details,
        "🕒",
        "Horaires",
        tag(tags, &["opening_hours"]).map(french_opening_hours),
        None,
    );

    if let Some(phone) = tag(tags, &["phone", "contact:phone"]) {
        let tel = phone.replace(' ', "");
        push_detail(
            &mut details,
            "📞",
            "Téléphone",
            Some(phone.to_string()),
            Some(format!("tel:{}", tel)),
        );
    }

    if let Some(website) = tag(tags, &["website", "contact:website"]) {
        push_detail(
            &mut details,
            "🌐",
            "Site web",
            Some(website.to_string()),
            website_url(website),
        );
    }

    push_detail(
        &mut details,
        "🚲",
        "Capacité",
        tag(tags, &["capacity"]).map(str::to_string),
        None,
    );

    push_detail(
        &mut details,
        "🅿️",
        "Type de stationnement",
        tag(tags, &["bicycle_parking"]).map(bicycle_parking_label),
        None,
    );

    push_detail(
        &mut details,
        "🚪",
        "Accès",
        tag(tags, &["access"]).map(access_label),
        None,
    );

    push_detail(
        &mut details,
        "♿",
        "Accessibilité",
        tag(tags, &["wheelchair"]).map(wheelchair_label),
        None,
    );

    push_detail(
        &mut details,
        "🏢",
        "Exploitant",
        tag(tags, &["operator"]).map(str::to_string),
        None,
    );

    push_detail(
        &mut details,
        "🏷️",
        "Marque",
        tag(tags, &["brand"]).map(str::to_string),
        None,
    );

    push_detail(
        &mut details,
        "🔗",
        "Réseau",
        tag(tags, &["network"]).map(str::to_string),
        None,
    );

    push_detail(
        &mut details,
        "ℹ️",
        "Description",
        tag(tags, &["description"]).map(str::to_string),
        None,
    );

    details
}

fn point_panel_data(name: String, tags: Option<Value>) -> (String, Option<String>, Vec<PointDetail>) {
    let tags = tags.unwrap_or(Value::Null);
    (name, category_for(&tags), details_for(&tags))
}

fn format_depth_cm(depth_cm: f64) -> String {
    let rounded = (depth_cm * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < 0.05 {
        format!("{rounded:.0} cm")
    } else {
        format!("{rounded:.1} cm").replace('.', ",")
    }
}

fn format_measurement_time(measured_at: DateTime<Utc>) -> String {
    let local = measured_at.with_timezone(&Montreal);
    format!(
        "{} {} à {}",
        local.day(),
        local.format_localized("%B %Y", Locale::fr_CA),
        local.format("%H:%M")
    )
}

fn snow_details(snow: &SnowPoint) -> Option<SnowPanelData> {
    if !snow.depth_cm.is_finite() || snow.depth_cm < MIN_SNOW_DEPTH_CM {
        return None;
    }

    let source = match snow.source.as_str() {
        "eccc-caldas" => "ECCC — CaLDAS-NSRPS (2,5 km)".to_string(),
        other => other.to_string(),
    };

    Some(SnowPanelData {
        quantity: format_depth_cm(snow.depth_cm),
        measured_at: format_measurement_time(snow.measured_at),
        source,
    })
}

pub async fn point_panel_lng_lat(
    Path((lng, lat)): Path<(f64, f64)>,
    state: State<VeloinfoState>,
) -> Json<JsonValue> {
    let point = search_db::get_point_info(&lng, &lat, &state.conn).await;
    let (name, category, details) = match point {
        Some(point) => {
            let tags = point
                .tags
                .as_deref()
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
            point_panel_data(point.name, tags)
        }
        None => (String::new(), None, Vec::new()),
    };

    let mut snow_point = snow_at_point(&state.conn, lng, lat).await;
    if snow_point.is_none() && !snow_analysis_available(&state.conn).await {
        // En développement, l'import automatique n'est pas lancé et la grille
        // peut être absente : on récupère l'analyse CaLDAS à la première demande.
        crate::utils::snow_on_ground::fetch_snow_on_ground_data(&state.conn).await;
        snow_point = snow_at_point(&state.conn, lng, lat).await;
    }
    let snow = snow_point.as_ref().and_then(snow_details);

    Json(json!({
        "name": name,
        "category": category,
        "details": details,
        "snow": snow
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detaille_un_point_nomme() {
        let tags = json!({
            "name": "Vélo Express",
            "shop": "bicycle",
            "addr:housenumber": "123",
            "addr:street": "Rue Saint-Denis",
            "addr:city": "Montréal",
            "opening_hours": "Mo-Fr 09:00-18:00",
            "website": "https://velo.example",
            "phone": "+1 514 555-1234",
            "capacity": "20"
        });
        let (_, category, details) = point_panel_data("Vélo Express".to_string(), Some(tags));

        assert_eq!(category.as_deref(), Some("Atelier vélo"));
        assert_eq!(details[0].label, "Adresse");
        assert_eq!(details[0].value, "123 Rue Saint-Denis, Montréal");
        assert!(details.iter().any(|detail| detail.label == "Horaires"));
        assert!(details
            .iter()
            .any(|detail| detail.label == "Site web" && detail.url.is_some()));
        assert!(details
            .iter()
            .any(|detail| detail.label == "Téléphone" && detail.url.as_deref() == Some("tel:+1514555-1234")));
        assert!(details.iter().any(|detail| detail.label == "Capacité"));
    }

    #[test]
    fn classe_les_points_cyclables() {
        assert_eq!(
            category_for(&json!({"amenity": "drinking_water"})).as_deref(),
            Some("Eau potable")
        );
        assert_eq!(
            category_for(&json!({"amenity": "bicycle_rental", "network": "Bixi"})).as_deref(),
            Some("Station Bixi")
        );
        assert_eq!(
            category_for(&json!({"leisure": "park"})).as_deref(),
            Some("Parc")
        );
    }

    #[test]
    fn franciser_les_horaires() {
        assert_eq!(
            french_opening_hours("Mo-Fr 07:30-17:00; Sa,Su 09:00-17:00"),
            "Lu-Ve 07:30-17:00; Sa,Di 09:00-17:00"
        );
        assert_eq!(
            french_opening_hours("Mo,We,Fr 09:00-18:00; PH off; 24/7"),
            "Lu,Me,Ve 09:00-18:00; Férié fermé; 24 h/24, 7 j/7"
        );
        assert_eq!(
            french_opening_hours("Mo-Fr 09:00-17:00 \"sur rendez-vous\""),
            "Lu-Ve 09:00-17:00 \"sur rendez-vous\""
        );
    }

    #[test]
    fn ignore_les_donnees_vides() {
        let tags = json!({
            "opening_hours": "   ",
            "website": "",
            "bicycle_parking": "stands"
        });
        let details = details_for(&tags);
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].label, "Type de stationnement");
        assert_eq!(details[0].value, "Supports");
    }

    #[test]
    fn formate_la_neige() {
        assert_eq!(format_depth_cm(0.0), "0 cm");
        assert_eq!(format_depth_cm(12.0), "12 cm");
        assert_eq!(format_depth_cm(2.5), "2,5 cm");
    }

    #[test]
    fn detaille_la_neige_au_sol_d_un_point() {
        let measured_at = DateTime::parse_from_rfc3339("2026-12-29T13:48:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let snow_point = SnowPoint {
            source: "eccc-caldas".to_string(),
            depth_cm: 18.0,
            measured_at,
        };
        let snow = snow_details(&snow_point).unwrap();

        assert_eq!(snow.quantity, "18 cm");
        assert_eq!(snow.measured_at, "29 décembre 2026 à 08:48");
        assert_eq!(snow.source, "ECCC — CaLDAS-NSRPS (2,5 km)");
    }

    #[test]
    fn n_affiche_pas_de_neige_quand_il_n_y_en_a_pas() {
        let measured_at = DateTime::parse_from_rfc3339("2026-12-29T13:48:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut snow_point = SnowPoint {
            source: "eccc-caldas".to_string(),
            depth_cm: 0.0,
            measured_at,
        };
        assert!(snow_details(&snow_point).is_none());

        snow_point.depth_cm = 0.5;
        assert!(snow_details(&snow_point).is_none());

        snow_point.depth_cm = 1.0;
        assert!(snow_details(&snow_point).is_some());
    }
}
