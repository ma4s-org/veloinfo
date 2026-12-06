//! Aperçus de partage (Open Graph / Twitter Cards).
//!
//! Quand une URL de la carte est collée dans Discord, Mastodon, Slack ou un
//! message texte, le client lit les balises `og:*` de la page et affiche
//! l'image fournie par `/preview.png`. Cette image est une capture Chromium
//! de la carte MapLibre, centrée sur la vue demandée.

use crate::activity_pub::map_image::{self, ViewPreview};
use axum::body::Body;
use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use lazy_static::lazy_static;
use std::collections::HashMap;
use std::env;

lazy_static! {
    static ref BASE_URL: String = env::var("VELOINFO_URL")
        .unwrap_or_else(|_| "http://localhost:3000".to_string())
        .trim_end_matches('/')
        .to_string();
}

/// Position par défaut, identique à `custom-elements/vi-main.js`.
pub const DEFAULT_LAT: f64 = 45.921066117828786;
pub const DEFAULT_LNG: f64 = -73.39899762303611;
pub const DEFAULT_ZOOM: f64 = 6.0;

/// Valeurs lues dans l'URL, sans échouer sur une entrée invalide : les
/// robots d'aperçu ne doivent jamais recevoir une erreur 400.
fn coord(
    params: &HashMap<String, String>,
    key: &str,
    min: f64,
    max: f64,
) -> Option<f64> {
    let value: f64 = params.get(key)?.trim().parse().ok()?;
    (value.is_finite() && value >= min && value <= max).then_some(value)
}

fn report_id(params: &HashMap<String, String>) -> Option<i64> {
    let value: i64 = params.get("report")?.trim().parse().ok()?;
    (value > 0).then_some(value)
}

fn marker(value: Option<f64>, other: Option<f64>) -> Option<(f64, f64)> {
    match (value, other) {
        (Some(lng), Some(lat)) => Some((lng, lat)),
        _ => None,
    }
}

fn route_markers(params: &HashMap<String, String>) -> Vec<(f64, f64)> {
    let start = marker(
        coord(params, "start_lng", -180.0, 180.0),
        coord(params, "start_lat", -85.0, 85.0),
    );
    let end = marker(
        coord(params, "end_lng", -180.0, 180.0),
        coord(params, "end_lat", -85.0, 85.0),
    );
    match (start, end) {
        (Some(start), Some(end)) => vec![start, end],
        _ => Vec::new(),
    }
}

fn point_marker(params: &HashMap<String, String>) -> Option<(f64, f64)> {
    marker(
        coord(params, "point_lng", -180.0, 180.0),
        coord(params, "point_lat", -85.0, 85.0),
    )
}

/// Construit la vue à partir des paramètres de la page d'accueil.
pub fn view_from_query(params: &HashMap<String, String>) -> ViewPreview {
    let lat = coord(params, "lat", -85.0, 85.0);
    let lng = coord(params, "lng", -180.0, 180.0);
    let zoom = coord(params, "zoom", 0.0, 22.0);

    if let (Some(lat), Some(lng)) = (lat, lng) {
        let mut markers = route_markers(params);
        if markers.is_empty() {
            if let Some(point) = point_marker(params) {
                markers.push(point);
            }
        }
        return ViewPreview {
            lat,
            lng,
            zoom: zoom.unwrap_or(DEFAULT_ZOOM).clamp(3.0, 20.0),
            markers,
        };
    }

    // URL d'itinéraire sans position de carte : on cadre le trajet entre ses
    // deux extrémités.
    let markers = route_markers(params);
    if markers.len() == 2 {
        let (start, end) = (markers[0], markers[1]);
        let lng = (start.0 + end.0) / 2.0;
        let lat = (start.1 + end.1) / 2.0;
        return ViewPreview {
            lat,
            lng,
            zoom: fit_zoom(lat, start, end).clamp(5.0, 16.0),
            markers,
        };
    }

    if let Some((lng, lat)) = point_marker(params) {
        return ViewPreview {
            lat,
            lng,
            zoom: 15.0,
            markers: vec![(lng, lat)],
        };
    }

    ViewPreview {
        lat: DEFAULT_LAT,
        lng: DEFAULT_LNG,
        zoom: DEFAULT_ZOOM,
        markers: Vec::new(),
    }
}

/// Niveau de zoom qui fait tenir les deux extrémités dans l'image.
fn fit_zoom(lat: f64, start: (f64, f64), end: (f64, f64)) -> f64 {
    let cos_lat = lat.to_radians().cos().max(0.05);
    let dx = (start.0 - end.0).abs() * 111_320.0 * cos_lat;
    let dy = (start.1 - end.1).abs() * 110_540.0;
    let span = dx.max(dy).max(200.0);
    // 70 % de la largeur de l'image, en mètres par pixel au zoom 0.
    ((156_543.033_92 * cos_lat * 1200.0 * 0.7) / span).log2()
}

/// Vue décrite telle quelle par les paramètres de `/preview.png` et de la page
/// de rendu interne (qui viennent de `ViewPreview::query_string`).
pub fn view_from_render_query(params: &HashMap<String, String>) -> ViewPreview {
    ViewPreview {
        lat: coord(params, "lat", -85.0, 85.0).unwrap_or(DEFAULT_LAT),
        lng: coord(params, "lng", -180.0, 180.0).unwrap_or(DEFAULT_LNG),
        zoom: coord(params, "zoom", 0.0, 22.0)
            .unwrap_or(DEFAULT_ZOOM)
            .clamp(3.0, 20.0),
        markers: parse_markers(params.get("markers").map(String::as_str)),
    }
}

fn parse_markers(value: Option<&str>) -> Vec<(f64, f64)> {
    let Some(value) = value else {
        return Vec::new();
    };
    value
        .split(';')
        .filter_map(|pair| {
            let (lng, lat) = pair.split_once(',')?;
            let lng: f64 = lng.trim().parse().ok()?;
            let lat: f64 = lat.trim().parse().ok()?;
            (lng.is_finite()
                && lat.is_finite()
                && (-180.0..=180.0).contains(&lng)
                && (-85.0..=85.0).contains(&lat))
            .then_some((lng, lat))
        })
        .take(2)
        .collect()
}

/// Métadonnées Open Graph injectées dans la page d'accueil.
#[derive(Debug, Clone)]
pub struct PreviewMeta {
    pub title: String,
    pub description: String,
    pub url: String,
    pub image: String,
}

impl PreviewMeta {
    pub fn from_query(params: &HashMap<String, String>) -> PreviewMeta {
        let view = view_from_query(params);
        // Les liens profonds vers une contribution (`/?report=42`) n'ont pas
        // de coordonnées tant que la carte n'a pas bougé : la vignette
        // ActivityPub, déjà centrée sur la géométrie, est alors le meilleur
        // aperçu.
        let has_view = coord(params, "lat", -85.0, 85.0).is_some()
            && coord(params, "lng", -180.0, 180.0).is_some();
        let image = match (report_id(params), has_view) {
            (Some(id), false) => format!("{}/report/{}/map.png", BASE_URL.as_str(), id),
            _ => format!("{}/preview.png?{}", BASE_URL.as_str(), view.query_string()),
        };
        let url = canonical_url(params);

        let (title, description) = if route_markers(params).len() == 2 {
            (
                "Itinéraire à vélo — Vélo info",
                "Itinéraire cyclable calculé par Vélo info.",
            )
        } else if params.contains_key("report") {
            (
                "Signalement — Vélo info",
                "Signalement collaboratif sur la carte cyclable.",
            )
        } else {
            (
                "Vélo info — La carte cyclable",
                "Pistes cyclables, travaux routiers, neige et signalements en temps réel.",
            )
        };

        PreviewMeta {
            title: title.to_string(),
            description: description.to_string(),
            url,
            image,
        }
    }
}

/// URL canonique : seuls les paramètres connus et numériques sont conservés,
/// ce qui évite de recopier un paramètre arbitraire dans la page.
fn canonical_url(params: &HashMap<String, String>) -> String {
    let mut pairs = Vec::new();
    for key in [
        "lat", "lng", "zoom", "point_lat", "point_lng", "start_lat", "start_lng",
        "end_lat", "end_lng",
    ] {
        if let Some(value) = coord(params, key, -180.0, 180.0) {
            pairs.push(format!("{key}={value}"));
        }
    }
    if let Some(report) = report_id(params) {
        pairs.push(format!("report={report}"));
    }

    if pairs.is_empty() {
        format!("{}/", BASE_URL.as_str())
    } else {
        format!("{}/?{}", BASE_URL.as_str(), pairs.join("&"))
    }
}

/// Image PNG de l'aperçu.
pub async fn preview_image(Query(params): Query<HashMap<String, String>>) -> Response {
    let view = view_from_render_query(&params);
    match map_image::render_view_map_cached(&view).await {
        Ok(png) => image_response(png, "public, max-age=86400"),
        Err(error) => {
            eprintln!("Aperçu de partage: génération de la carte: {:#}", error);
            // Une image de repli évite un aperçu cassé, mais on ne la met pas
            // en cache pour retenter Chromium à la prochaine visite.
            image_response(map_image::render_brand_placeholder(), "no-store")
        }
    }
}

fn image_response(png: Vec<u8>, cache_control: &'static str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, cache_control)
        .body(Body::from(png))
        .unwrap()
}

/// Page intermédiaire chargée par Chromium headless pour capturer la carte.
pub async fn preview_render_page(
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let view = view_from_render_query(&params);
    match map_image::view_map_html(&view, BASE_URL.as_str()) {
        Ok(html) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(html))
            .unwrap(),
        Err(error) => {
            eprintln!("Aperçu de partage: page de rendu: {:#}", error);
            (StatusCode::INTERNAL_SERVER_ERROR, "aperçu indisponible").into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn reprend_la_position_de_l_url() {
        let view = view_from_query(&params(&[
            ("lat", "45.5"),
            ("lng", "-73.6"),
            ("zoom", "14.5"),
        ]));
        assert_eq!((view.lat, view.lng, view.zoom), (45.5, -73.6, 14.5));
        assert!(view.markers.is_empty());
    }

    #[test]
    fn ignore_les_parametres_invalides() {
        let view = view_from_query(&params(&[
            ("lat", "nord"),
            ("lng", "999"),
            ("zoom", "-4"),
        ]));
        assert_eq!((view.lat, view.lng), (DEFAULT_LAT, DEFAULT_LNG));
        assert_eq!(view.zoom, DEFAULT_ZOOM);
    }

    #[test]
    fn cadre_un_itineraire_sans_position() {
        let view = view_from_query(&params(&[
            ("start_lat", "45.50"),
            ("start_lng", "-73.60"),
            ("end_lat", "45.55"),
            ("end_lng", "-73.55"),
        ]));
        assert_eq!(view.markers.len(), 2);
        assert!((view.lat - 45.525).abs() < 1e-9);
        assert!((view.lng + 73.575).abs() < 1e-9);
        assert!(view.zoom >= 5.0 && view.zoom <= 16.0);
    }

    #[test]
    fn un_lien_de_signalement_reutilise_sa_vignette() {
        let meta = PreviewMeta::from_query(&params(&[("report", "42")]));
        assert!(meta.image.ends_with("/report/42/map.png"));

        // Une position explicite prime : on montre la vue réellement partagée.
        let meta = PreviewMeta::from_query(&params(&[
            ("report", "42"),
            ("lat", "45.5"),
            ("lng", "-73.6"),
            ("zoom", "14"),
        ]));
        assert!(meta.image.contains("/preview.png?"));
    }

    #[test]
    fn l_url_canonique_ne_conserve_que_les_coordonnees() {
        let url = canonical_url(&params(&[
            ("lat", "45.5"),
            ("lng", "-73.6"),
            ("zoom", "12"),
            ("evil", "<script>"),
        ]));
        assert!(url.ends_with("/?lat=45.5&lng=-73.6&zoom=12"));
        assert!(!url.contains("script"));
    }

    #[test]
    fn l_image_d_apercu_reprend_les_reperes() {
        let view = view_from_render_query(&params(&[
            ("lat", "45.5"),
            ("lng", "-73.6"),
            ("zoom", "13"),
            ("markers", "-73.60,45.50;-73.55,45.55"),
        ]));
        assert_eq!(view.markers, vec![(-73.6, 45.5), (-73.55, 45.55)]);
        let query = view.query_string();
        assert!(query.contains("markers=-73.60000,45.50000;-73.55000,45.55000"));
    }
}
