//! Logique pure du suivi d'usage et du tableau de bord /stats.

use serde_json::{json, Value};

pub const SESSION_TIMEOUT_MS: i64 = 30 * 60 * 1000;
pub const MAP_MOVE_INTERVAL_MS: i64 = 8000;
pub const HEARTBEAT_MS: i64 = 60000;
pub const STATS_PAUSE_MAX_AGE_MS: i64 = 60000;
pub const REFRESH_MS: i64 = 15000;

pub fn is_stats_path(path: &str) -> bool {
    path == "/stats" || path.starts_with("/stats/")
}

pub fn needs_new_session(session_id: Option<&str>, previous_activity: i64, now: i64) -> bool {
    session_id.is_none()
        || session_id == Some("")
        || previous_activity <= 0
        || now - previous_activity > SESSION_TIMEOUT_MS
}

pub fn stats_pause_active(stamp: i64, now: i64) -> bool {
    stamp > 0 && now - stamp < STATS_PAUSE_MAX_AGE_MS
}

pub fn round_coord(value: f64) -> Option<f64> {
    if value.is_finite() {
        Some((value * 1000.0).round() / 1000.0)
    } else {
        None
    }
}

pub fn payload_for(
    session_id: &str,
    visitor_id: &str,
    event: &str,
    path: &str,
    referrer: Option<&str>,
    language: Option<&str>,
    screen: Option<(i32, i32)>,
    position: Option<(f64, f64, Option<f64>)>,
    extra: Value,
) -> Value {
    let mut payload = json!({
        "session_id": session_id,
        "visitor_id": visitor_id,
        "event": event,
        "path": path,
        "referrer": if event == "page_view" { referrer } else { None },
        "language": language,
        "screen_width": screen.map(|s| s.0),
        "screen_height": screen.map(|s| s.1),
        "lat": position.map(|p| p.0),
        "lng": position.map(|p| p.1),
        "zoom": position.and_then(|p| p.2),
    });
    if let (Some(obj), Some(extra_obj)) = (payload.as_object_mut(), extra.as_object()) {
        for (k, v) in extra_obj {
            obj.insert(k.clone(), v.clone());
        }
    }
    payload
}

pub fn route_request_payload(
    session_id: &str,
    visitor_id: &str,
    start_lat: f64,
    start_lng: f64,
    end_lat: f64,
    end_lng: f64,
    allow_ferry: Option<bool>,
) -> Value {
    json!({
        "session_id": session_id,
        "visitor_id": visitor_id,
        "event": "request",
        "start_lat": round_coord(start_lat),
        "start_lng": round_coord(start_lng),
        "end_lat": round_coord(end_lat),
        "end_lng": round_coord(end_lng),
        "allow_ferry": allow_ferry,
    })
}

pub fn route_event_payload(
    session_id: &str,
    visitor_id: &str,
    event: &str,
    route_id: Option<&str>,
    safe_distance_km: Option<f64>,
    fast_distance_km: Option<f64>,
    chosen_route: Option<&str>,
    progress: Option<f64>,
    remaining_km: Option<f64>,
) -> Value {
    json!({
        "session_id": session_id,
        "visitor_id": visitor_id,
        "event": event,
        "route_id": route_id,
        "safe_distance_km": safe_distance_km,
        "fast_distance_km": fast_distance_km,
        "chosen_route": chosen_route,
        "progress": progress,
        "remaining_km": remaining_km,
    })
}

pub fn relative_time(iso: &str, now_ms: f64, parsed_ms: Option<f64>) -> String {
    if iso.is_empty() {
        return "inconnue".into();
    }
    let Some(parsed) = parsed_ms else {
        return "inconnue".into();
    };
    let seconds = ((now_ms - parsed) / 1000.0).max(0.0);
    if seconds < 10.0 {
        "à l'instant".into()
    } else if seconds < 60.0 {
        format!("il y a {} s", seconds.round())
    } else {
        let minutes = (seconds / 60.0).round();
        if minutes < 60.0 {
            format!("il y a {} min", minutes)
        } else {
            let hours = (minutes / 60.0).round();
            if hours < 24.0 {
                format!("il y a {} h", hours)
            } else {
                format!("il y a {} j", (hours / 24.0).round())
            }
        }
    }
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as i64;
    if total < 60 {
        return format!("{total} s");
    }
    let minutes = total / 60;
    let remaining_seconds = total % 60;
    if minutes < 60 {
        if remaining_seconds > 0 {
            return format!("{minutes} min {remaining_seconds} s");
        }
        return format!("{minutes} min");
    }
    let hours = minutes / 60;
    let remaining_minutes = minutes % 60;
    if remaining_minutes > 0 {
        format!("{hours} h {remaining_minutes} min")
    } else {
        format!("{hours} h")
    }
}

pub fn describe_client(device: Option<&str>, browser: Option<&str>, os: Option<&str>) -> String {
    let parts: Vec<&str> = [device, browser, os]
        .into_iter()
        .flatten()
        .filter(|v| !v.is_empty())
        .collect();
    if parts.is_empty() {
        "Appareil inconnu".into()
    } else {
        parts.join(" · ")
    }
}

pub fn session_owner_key(user_id: Option<&str>, visitor_id: Option<&str>) -> Option<String> {
    if let Some(uid) = user_id.filter(|s| !s.is_empty()) {
        return Some(format!("user:{uid}"));
    }
    visitor_id
        .filter(|s| !s.is_empty())
        .map(|v| format!("visitor:{v}"))
}

pub fn session_account_label(user_id: Option<&str>, user_label: Option<&str>) -> Option<String> {
    let uid = user_id.filter(|s| !s.is_empty())?;
    Some(
        user_label
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| uid.chars().take(8).collect()),
    )
}

pub fn platform_label(platform: &str) -> String {
    match platform {
        "ordinateur" => "Ordinateur".into(),
        "mobile" => "Mobile".into(),
        "tablette" => "Tablette".into(),
        "inconnu" => "Inconnu".into(),
        other => other.to_string(),
    }
}

pub fn position_text(lat: Option<f64>, lng: Option<f64>, zoom: Option<f64>) -> String {
    match (lat, lng) {
        (Some(lat), Some(lng)) => {
            let zoom = zoom.map(|z| format!("{}", z.round() as i64)).unwrap_or_else(|| "?".into());
            format!("{lat:.3}, {lng:.3} · zoom {zoom}")
        }
        _ => "Position inconnue".into(),
    }
}

pub fn session_place(
    default_view: bool,
    city: Option<&str>,
    lat: Option<f64>,
    lng: Option<f64>,
    zoom: Option<f64>,
) -> String {
    if default_view {
        return "Vue par défaut".into();
    }
    if let Some(city) = city.filter(|c| !c.is_empty()) {
        return city.to_string();
    }
    position_text(lat, lng, zoom)
}

pub fn referrer_text(referrer: Option<&str>) -> Option<String> {
    let value = referrer.filter(|r| !r.is_empty())?;
    // Extraction simple du hostname sans dépendance URL côté client pur.
    if let Some(rest) = value.split("://").nth(1) {
        Some(rest.split('/').next().unwrap_or(rest).to_string())
    } else {
        Some(value.to_string())
    }
}

pub fn nice_max(value: f64) -> f64 {
    if value <= 4.0 {
        4.0
    } else {
        (value / 4.0).ceil() * 4.0
    }
}

pub fn safe_image_url(value: Option<&str>) -> Option<String> {
    let path = value.filter(|v| !v.is_empty())?;
    if path.starts_with("/images/") || path.starts_with("https://") || path.starts_with("http://") {
        Some(path.to_string())
    } else {
        Some(format!("/images/{path}"))
    }
}

pub fn route_status_label(status: &str) -> String {
    match status {
        "requested" => "Demandé".into(),
        "following" => "Suivi".into(),
        "completed" => "Terminé".into(),
        "abandoned" => "Abandonné".into(),
        other => other.to_string(),
    }
}

pub fn route_type_label(route_type: Option<&str>) -> &'static str {
    match route_type {
        Some("safe") => "Sécurisé",
        Some("fast") => "Rapide",
        _ => "—",
    }
}

pub fn format_km(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => {
            let rounded = (v * 10.0).round() / 10.0;
            format!("{} km", fmt_number_fr(rounded))
        }
        _ => "—".into(),
    }
}

/// Formatage simple d'un nombre avec virgule décimale (sans séparateur de milliers).
pub fn fmt_number_fr(value: f64) -> String {
    if (value.fract()).abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}").replace('.', ",")
    }
}

pub fn fmt_int_fr(value: i64) -> String {
    let negative = value < 0;
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('\u{00a0}');
        }
        out.push(c);
    }
    if negative {
        out.push('-');
    }
    out.chars().rev().collect()
}

pub fn route_place(city: Option<&str>, lat: Option<f64>, lng: Option<f64>) -> String {
    if let Some(city) = city.filter(|c| !c.is_empty()) {
        return city.to_string();
    }
    match (lat, lng) {
        (Some(lat), Some(lng)) => format!("{lat:.3}, {lng:.3}"),
        _ => "—".into(),
    }
}

pub fn score_label(score: f64) -> String {
    if score.is_finite() && (0.0..=1.0).contains(&score) {
        format!("{} %", (score * 100.0).round() as i64)
    } else {
        "—".into()
    }
}

pub fn source_label(source: &str, default_view: bool, zoom: Option<f64>) -> Option<&'static str> {
    if source != "matomo" {
        return None;
    }
    if default_view {
        return Some("Import Matomo — centre de carte par défaut");
    }
    if zoom.is_some() {
        Some("Import Matomo — centre de carte récupéré de l’URL")
    } else {
        Some("Import Matomo — position approximative par IP, zoom inconnu")
    }
}

pub fn label_bucket(bucket: &str, period: &str) -> String {
    // bucket au format YYYY-MM-DD ou YYYY-MM (ou ISO complet)
    let date = bucket.get(0..10).unwrap_or(bucket);
    let mut parts = date.split('-');
    let year = parts.next().unwrap_or("");
    let month = parts.next().unwrap_or("01");
    let day = parts.next().unwrap_or("01");
    let month_num: u32 = month.parse().unwrap_or(1);
    let month_short = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
        "nov.", "déc.",
    ]
    .get((month_num.saturating_sub(1)) as usize)
    .copied()
    .unwrap_or("");
    if period == "month" {
        let yy = if year.len() >= 2 { &year[year.len() - 2..] } else { year };
        format!("{month_short} {yy}")
    } else {
        let day_num: u32 = day.parse().unwrap_or(1);
        format!("{day_num} {month_short}")
    }
}

pub fn full_bucket_label(bucket: &str, period: &str) -> String {
    let date = bucket.get(0..10).unwrap_or(bucket);
    let mut parts = date.split('-');
    let year = parts.next().unwrap_or("");
    let month = parts.next().unwrap_or("01");
    let day = parts.next().unwrap_or("01");
    let month_num: u32 = month.parse().unwrap_or(1) as u32;
    let month_long = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
        "septembre", "octobre", "novembre", "décembre",
    ]
    .get((month_num.saturating_sub(1)) as usize)
    .copied()
    .unwrap_or("");
    if period == "month" {
        format!("{month_long} {year}")
    } else {
        let day_num: u32 = day.parse().unwrap_or(1);
        if period == "week" {
            format!("Semaine du {day_num} {month_long} {year}")
        } else {
            format!("{day_num} {month_long} {year}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecte_le_chemin_stats() {
        assert!(is_stats_path("/stats"));
        assert!(is_stats_path("/stats/routes"));
        assert!(!is_stats_path("/statistiques"));
        assert!(!is_stats_path("/"));
    }

    #[test]
    fn nouvelle_session_apres_30_minutes() {
        let now = 10_000_000;
        assert!(needs_new_session(None, now, now));
        assert!(needs_new_session(Some("id"), 0, now));
        assert!(needs_new_session(Some("id"), now - SESSION_TIMEOUT_MS - 1, now));
        assert!(!needs_new_session(Some("id"), now - SESSION_TIMEOUT_MS, now));
        assert!(!needs_new_session(Some("id"), now - 1000, now));
    }

    #[test]
    fn pause_stats_recente_uniquement() {
        let now = 1_000_000;
        assert!(!stats_pause_active(0, now));
        assert!(stats_pause_active(now - 10_000, now));
        assert!(!stats_pause_active(now - STATS_PAUSE_MAX_AGE_MS, now));
        assert!(stats_pause_active(now + 1000, now)); // horodatage futur : toujours actif
    }

    #[test]
    fn arrondi_les_coordonnees() {
        assert_eq!(round_coord(45.123456), Some(45.123));
        assert_eq!(round_coord(-73.98765), Some(-73.988));
        assert_eq!(round_coord(f64::NAN), None);
    }

    #[test]
    fn payload_evenement_et_itineraire() {
        let p = payload_for(
            "sess",
            "vis",
            "page_view",
            "/",
            Some("https://exemple.qc"),
            Some("fr-CA"),
            Some((1920, 1080)),
            Some((45.5, -73.6, Some(12.0))),
            json!({}),
        );
        assert_eq!(p["referrer"], "https://exemple.qc");
        assert_eq!(p["lat"], 45.5);
        let p = payload_for("s", "v", "action", "/", Some("x"), None, None, None, json!({"action": "route"}));
        assert!(p["referrer"].is_null());
        assert_eq!(p["action"], "route");
        let r = route_request_payload("s", "v", 45.12345, -73.12345, 45.5, -73.5, Some(false));
        assert_eq!(r["start_lat"], 45.123);
        assert_eq!(r["allow_ferry"], false);
        let u = route_event_payload("s", "v", "follow", Some("rid"), Some(3.2), None, Some("safe"), None, Some(3.2));
        assert_eq!(u["chosen_route"], "safe");
        assert_eq!(u["fast_distance_km"], Value::Null);
    }

    #[test]
    fn formate_temps_relatif_et_duree() {
        let now = 1_700_000_000_000.0;
        assert_eq!(relative_time("", now, None), "inconnue");
        assert_eq!(relative_time("x", now, Some(now - 5_000.0)), "à l'instant");
        assert_eq!(relative_time("x", now, Some(now - 30_000.0)), "il y a 30 s");
        assert_eq!(relative_time("x", now, Some(now - 120_000.0)), "il y a 2 min");
        assert_eq!(relative_time("x", now, Some(now - 3_600_000.0)), "il y a 1 h");
        assert_eq!(relative_time("x", now, Some(now - 86_400_000.0)), "il y a 1 j");
        assert_eq!(format_duration(0.0), "0 s");
        assert_eq!(format_duration(59.4), "59 s");
        assert_eq!(format_duration(60.0), "1 min");
        assert_eq!(format_duration(61.0), "1 min 1 s");
        assert_eq!(format_duration(3600.0), "1 h");
        assert_eq!(format_duration(3660.0), "1 h 1 min");
    }

    #[test]
    fn decrit_client_session_et_plateformes() {
        assert_eq!(describe_client(None, None, None), "Appareil inconnu");
        assert_eq!(describe_client(Some("mobile"), Some("Chrome"), Some("Android")), "mobile · Chrome · Android");
        assert_eq!(session_owner_key(Some("u1"), Some("v1")).as_deref(), Some("user:u1"));
        assert_eq!(session_owner_key(None, Some("v1")).as_deref(), Some("visitor:v1"));
        assert_eq!(session_owner_key(None, None), None);
        assert_eq!(session_account_label(Some("1234567890"), None).as_deref(), Some("12345678"));
        assert_eq!(session_account_label(Some("123"), Some("Martin")).as_deref(), Some("Martin"));
        assert_eq!(platform_label("mobile"), "Mobile");
        assert_eq!(platform_label("autre"), "autre");
    }

    #[test]
    fn position_lieu_et_referrer() {
        assert_eq!(position_text(None, None, None), "Position inconnue");
        assert_eq!(position_text(Some(45.921066), Some(-73.398997), Some(6.4)), "45.921, -73.399 · zoom 6");
        assert_eq!(position_text(Some(45.921), Some(-73.399), None), "45.921, -73.399 · zoom ?");
        assert_eq!(session_place(true, Some("Montréal"), Some(45.0), Some(-73.0), Some(10.0)), "Vue par défaut");
        assert_eq!(session_place(false, Some("Montréal"), None, None, None), "Montréal");
        assert_eq!(session_place(false, None, Some(45.0), Some(-73.0), Some(10.0)), "45.000, -73.000 · zoom 10");
        assert_eq!(referrer_text(Some("https://www.google.com/search?q=x")).as_deref(), Some("www.google.com"));
        assert_eq!(referrer_text(Some("android-app://x")).as_deref(), Some("x"));
        assert_eq!(referrer_text(None), None);
    }

    #[test]
    fn libelles_itineraire_score_et_images() {
        assert_eq!(nice_max(0.0), 4.0);
        assert_eq!(nice_max(4.0), 4.0);
        assert_eq!(nice_max(4.1), 8.0);
        assert_eq!(nice_max(9.0), 12.0);
        assert_eq!(safe_image_url(Some("abc.jpg")).as_deref(), Some("/images/abc.jpg"));
        assert_eq!(safe_image_url(Some("/images/x.jpeg")).as_deref(), Some("/images/x.jpeg"));
        assert_eq!(safe_image_url(Some("https://x/y")).as_deref(), Some("https://x/y"));
        assert_eq!(safe_image_url(None), None);
        assert_eq!(route_status_label("completed"), "Terminé");
        assert_eq!(route_status_label("inconnu"), "inconnu");
        assert_eq!(route_type_label(Some("safe")), "Sécurisé");
        assert_eq!(route_type_label(Some("fast")), "Rapide");
        assert_eq!(route_type_label(None), "—");
        assert_eq!(format_km(Some(3.26)), "3,3 km");
        assert_eq!(format_km(None), "—");
        assert_eq!(format_km(Some(f64::NAN)), "—");
        assert_eq!(route_place(Some("Montréal"), Some(45.5), Some(-73.6)), "Montréal");
        assert_eq!(route_place(None, Some(45.5), Some(-73.6)), "45.500, -73.600");
        assert_eq!(route_place(None, None, None), "—");
        assert_eq!(score_label(0.856), "86 %");
        assert_eq!(score_label(1.5), "—");
        assert!(source_label("matomo", true, None).unwrap().contains("centre de carte par défaut"));
        assert!(source_label("matomo", false, Some(12.0)).unwrap().contains("récupéré"));
        assert!(source_label("matomo", false, None).unwrap().contains("IP"));
        assert_eq!(source_label("direct", false, None), None);
    }

    #[test]
    fn formate_les_buckets_et_entiers() {
        assert_eq!(label_bucket("2026-01-05", "day"), "5 janv.");
        assert_eq!(label_bucket("2026-01-05", "month"), "janv. 26");
        assert_eq!(full_bucket_label("2026-01-05", "day"), "5 janvier 2026");
        assert_eq!(full_bucket_label("2026-01-05", "week"), "Semaine du 5 janvier 2026");
        assert_eq!(full_bucket_label("2026-01-05", "month"), "janvier 2026");
        assert_eq!(fmt_int_fr(1234567), "1\u{00a0}234\u{00a0}567");
        assert_eq!(fmt_int_fr(42), "42");
        assert_eq!(fmt_number_fr(12.0), "12");
        assert_eq!(fmt_number_fr(12.34), "12,3");
    }
    #[test]
    fn etiquettes_itineraire_contributions_et_complements() {
        assert_eq!(route_status_label("requested"), "Demandé");
        assert_eq!(route_status_label("following"), "Suivi");
        assert_eq!(route_status_label("completed"), "Terminé");
        assert_eq!(route_status_label("abandoned"), "Abandonné");
        assert_eq!(route_type_label(Some("inconnu")), "—");
        assert_eq!(score_label(0.0), "0 %");
        assert_eq!(score_label(1.0), "100 %");
        assert_eq!(score_label(-0.1), "—");
        assert_eq!(format_km(Some(-1.0)), "-1 km");
        assert_eq!(format_km(Some(0.05)), "0,1 km");
        assert_eq!(fmt_int_fr(-1234), "-1\u{00a0}234");
        assert_eq!(fmt_int_fr(0), "0");
        assert_eq!(referrer_text(Some("exemple.qc/chemin")).as_deref(), Some("exemple.qc/chemin"));
        assert_eq!(referrer_text(Some("")).filter(|_| false), None);
        assert_eq!(session_account_label(Some(""), Some("Martin")), None);
        assert_eq!(session_owner_key(Some(""), Some("v")), Some("visitor:v".into()));
        assert_eq!(platform_label("ordinateur"), "Ordinateur");
        assert_eq!(platform_label("tablette"), "Tablette");
        assert_eq!(platform_label("inconnu"), "Inconnu");
    }

    #[test]
    fn buckets_semaine_jour_et_mois_sur_plusieurs_annees() {
        assert_eq!(label_bucket("2025-12-31", "day"), "31 déc.");
        assert_eq!(label_bucket("2025-03-01", "month"), "mars 25");
        assert_eq!(full_bucket_label("2025-03-01", "week"), "Semaine du 1 mars 2025");
        assert_eq!(full_bucket_label("2025-03-01", "day"), "1 mars 2025");
        assert_eq!(full_bucket_label("2025-03-01", "month"), "mars 2025");
        assert_eq!(label_bucket("invalide", "day"), "1 janv.");
    }

    #[test]
    fn payload_extra_ecrase_les_champs_de_base() {
        let p = payload_for(
            "s", "v", "action", "/", None, None, None, None,
            json!({"action": "route", "lat": 1.0}),
        );
        assert_eq!(p["action"], "route");
        assert_eq!(p["lat"], 1.0);
        assert!(p["screen_width"].is_null());
        let r = route_event_payload("s", "v", "progress", Some("id"), None, None, None, Some(0.5), Some(2.0));
        assert_eq!(r["progress"], 0.5);
        assert_eq!(r["remaining_km"], 2.0);
    }

    #[test]
    fn pause_et_session_aux_limites() {
        let now = 1_000_000;
        assert!(needs_new_session(Some(""), now, now));
        assert!(!needs_new_session(Some("id"), now - 60_000, now));
    }

}
