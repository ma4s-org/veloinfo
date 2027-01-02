use crate::dom;
use crate::app::Local;
use crate::usage_logic::*;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

const STATS_PAUSE_KEY: &str = "vi_usage_stats_pause";

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct Session {
    #[serde(default)]
    id: String,
    #[serde(default)]
    visitor_id: Option<String>,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    user_label: Option<String>,
    #[serde(default)]
    started_at: String,
    #[serde(default)]
    last_seen: String,
    #[serde(default)]
    duration_seconds: f64,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lng: Option<f64>,
    #[serde(default)]
    zoom: Option<f64>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    page_views: i32,
    #[serde(default)]
    events: i32,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    browser: Option<String>,
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    referrer: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    city_distance_km: Option<f64>,
    #[serde(default)]
    default_view: bool,
    #[serde(default)]
    live: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct PlatformShare {
    #[serde(default)]
    platform: String,
    #[serde(default)]
    sessions: i64,
    #[serde(default)]
    percentage: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct PlatformBreakdown {
    #[serde(default)]
    device: Vec<PlatformShare>,
    #[serde(default)]
    os: Vec<PlatformShare>,
    #[serde(default)]
    browser: Vec<PlatformShare>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct UsageStats {
    #[serde(default)]
    live: i64,
    #[serde(default)]
    sessions_24h: i64,
    #[serde(default)]
    sessions_total: i64,
    #[serde(default)]
    page_views_24h: i64,
    #[serde(default)]
    actions_24h: i64,
    #[serde(default)]
    avg_duration_seconds: f64,
    #[serde(default)]
    platforms: PlatformBreakdown,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SessionsResponse {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    stats: UsageStats,
    #[serde(default)]
    sessions: Vec<Session>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct VisitorResponse {
    #[serde(default)]
    sessions: Vec<Session>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct TrafficBucket {
    #[serde(default)]
    bucket: String,
    #[serde(default)]
    sessions: i64,
    #[serde(default)]
    page_views: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct TrafficTotals {
    #[serde(default)]
    sessions: i64,
    #[serde(default)]
    page_views: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct TrafficResponse {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    buckets: Vec<TrafficBucket>,
    #[serde(default)]
    totals: TrafficTotals,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct RouteStats {
    #[serde(default)]
    requests: i64,
    #[serde(default)]
    followed: i64,
    #[serde(default)]
    completed: i64,
    #[serde(default)]
    abandoned: i64,
    #[serde(default)]
    completion_rate: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct RouteJson {
    #[serde(default)]
    id: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    start_lat: f64,
    #[serde(default)]
    start_lng: f64,
    #[serde(default)]
    end_lat: f64,
    #[serde(default)]
    end_lng: f64,
    #[serde(default)]
    start_city: Option<String>,
    #[serde(default)]
    end_city: Option<String>,
    #[serde(default)]
    start_place: Option<String>,
    #[serde(default)]
    end_place: Option<String>,
    #[serde(default)]
    safe_distance_km: Option<f64>,
    #[serde(default)]
    fast_distance_km: Option<f64>,
    #[serde(default)]
    chosen_route: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    progress: f64,
    #[serde(default)]
    remaining_km: Option<f64>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    browser: Option<String>,
    #[serde(default)]
    os: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct RoutesResponse {
    #[serde(default)]
    stats: RouteStats,
    #[serde(default)]
    routes: Vec<RouteJson>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct ContributionStats {
    #[serde(default)]
    reports: i64,
    #[serde(default)]
    comments: i64,
    #[serde(default)]
    photos: i64,
    #[serde(default)]
    contributors: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Contributor {
    #[serde(default)]
    name: String,
    #[serde(default)]
    contributions: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct ContributionJson {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    id: i32,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    user_name: String,
    #[serde(default)]
    score: f64,
    #[serde(default)]
    lat: f64,
    #[serde(default)]
    lng: f64,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default)]
    photo_path_thumbnail: Option<String>,
    #[serde(default)]
    report_id: i32,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct ContributionsResponse {
    #[serde(default)]
    stats: ContributionStats,
    #[serde(default)]
    top_contributors: Vec<Contributor>,
    #[serde(default)]
    contributions: Vec<ContributionJson>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
struct RouteGeometryJson {
    #[serde(default)]
    found: bool,
    #[serde(default)]
    coordinates: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    error: Option<String>,
}

fn parse_time_ms(iso: &str) -> Option<f64> {
    let date = js_sys::Date::new(&JsValue::from_str(iso));
    let t = date.get_time();
    if t.is_finite() {
        Some(t)
    } else {
        None
    }
}


fn format_datetime_fr(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let date = js_sys::Date::new(&JsValue::from_str(iso));
    date.to_locale_string("fr-CA", &JsValue::UNDEFINED)
        .as_string()
        .unwrap_or_else(|| iso.to_string())
}

fn add_usage_layers(map: &JsValue) {
    use crate::map::{call, js_obj, js_value};
    let empty = serde_json::json!({"type": "FeatureCollection", "features": []});
    let sessions_source = js_obj(&[
        ("type", JsValue::from_str("geojson")),
        ("data", js_value(&empty)),
    ]);
    call(map, "addSource", &[JsValue::from_str("usage-sessions"), sessions_source]);
    let heat = serde_json::json!({
        "id": "usage-heat", "type": "heatmap", "source": "usage-sessions", "maxzoom": 15,
        "paint": {
            "heatmap-weight": ["interpolate", ["linear"], ["get", "page_views"], 1, 0.45, 20, 1],
            "heatmap-intensity": ["interpolate", ["linear"], ["zoom"], 3, 0.55, 10, 0.9],
            "heatmap-radius": ["interpolate", ["linear"], ["zoom"], 3, 20, 8, 32, 14, 54],
            "heatmap-opacity": ["interpolate", ["linear"], ["zoom"], 9, 0.55, 15, 0.15],
            "heatmap-color": ["interpolate", ["linear"], ["heatmap-density"],
                0, "rgba(37, 99, 235, 0)", 0.25, "rgba(37, 99, 235, 0.32)",
                0.5, "rgba(22, 163, 74, 0.5)", 0.75, "rgba(245, 158, 11, 0.66)",
                1, "rgba(220, 38, 38, 0.8)"]
        }
    });
    call(map, "addLayer", &[js_value(&heat)]);
    let halo = serde_json::json!({
        "id": "usage-live-halo", "type": "circle", "source": "usage-sessions",
        "filter": ["==", ["get", "live"], true],
        "paint": {"circle-radius": 17, "circle-color": "rgb(22, 163, 74)", "circle-opacity": 0.16}
    });
    call(map, "addLayer", &[js_value(&halo)]);
    let points = serde_json::json!({
        "id": "usage-points", "type": "circle", "source": "usage-sessions",
        "paint": {
            "circle-radius": ["interpolate", ["linear"], ["zoom"], 3, 5, 8, 8, 14, 12],
            "circle-color": ["case", ["==", ["get", "live"], true], "rgb(22, 163, 74)",
                ["==", ["get", "recent"], true], "rgb(37, 99, 235)", "rgb(148, 163, 184)"],
            "circle-opacity": 0.88, "circle-stroke-color": "white", "circle-stroke-width": 1.5
        }
    });
    call(map, "addLayer", &[js_value(&points)]);

    let visitor_source = js_obj(&[
        ("type", JsValue::from_str("geojson")),
        ("data", js_value(&empty)),
    ]);
    call(map, "addSource", &[JsValue::from_str("usage-visitor-sessions"), visitor_source]);
    let visitor_halo = serde_json::json!({
        "id": "usage-visitor-halo", "type": "circle", "source": "usage-visitor-sessions",
        "paint": {
            "circle-radius": ["case", ["==", ["get", "selected"], true], 21, 16],
            "circle-color": "rgb(249, 115, 22)", "circle-opacity": 0.18
        }
    });
    call(map, "addLayer", &[js_value(&visitor_halo)]);
    let visitor_points = serde_json::json!({
        "id": "usage-visitor-points", "type": "circle", "source": "usage-visitor-sessions",
        "paint": {
            "circle-radius": ["case", ["==", ["get", "selected"], true], 10, 7],
            "circle-color": ["case", ["==", ["get", "selected"], true], "rgb(194, 65, 12)", "rgb(249, 115, 22)"],
            "circle-opacity": 0.95, "circle-stroke-color": "white", "circle-stroke-width": 2
        }
    });
    call(map, "addLayer", &[js_value(&visitor_points)]);
}

fn set_stats_pause(active: bool) {
    let local = dom::local_storage();
    if active {
        dom::storage_set(&local, STATS_PAUSE_KEY, &dom::now_ms().to_string());
    } else {
        dom::storage_remove(&local, STATS_PAUSE_KEY);
    }
}


fn hover_none() -> bool {
    js_sys::Reflect::get(&dom::window(), &JsValue::from_str("matchMedia"))
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        .and_then(|f| f.call1(&dom::window(), &JsValue::from_str("(hover: none)")).ok())
        .and_then(|mql| js_sys::Reflect::get(&mql, &JsValue::from_str("matches")).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn route_preview_position(ev: &web_sys::MouseEvent) -> String {
    let Some(target) = ev.current_target() else { return String::new() };
    let Ok(element) = target.dyn_into::<web_sys::Element>() else { return String::new() };
    let rect = element.get_bounding_client_rect();
    let vw = dom::window().inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1200.0);
    let vh = dom::window().inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
    let gap = 12.0;
    let width = 340.0;
    let height = 240.0;
    let mut left = rect.right() + gap;
    if left + width > vw - 8.0 {
        left = rect.left() - width - gap;
    }
    if left < 8.0 {
        left = rect.left().clamp(8.0, (vw - width - 8.0).max(8.0));
    }
    let mut top = rect.top() - 8.0;
    if top + height > vh - 8.0 {
        top = vh - height - 8.0;
    }
    top = top.max(8.0);
    format!("left: {}px; top: {}px;", left.round(), top.round())
}

fn hide_route_preview(
    route_preview: RwSignal<Option<RouteJson>>,
    route_geometry: RwSignal<Option<Vec<[f64; 2]>>>,
    preview_token: Local<std::cell::Cell<u32>>,
    preview_timer: Local<std::cell::Cell<i32>>,
) {
    let timer = preview_timer.get();
    if timer != 0 {
        let _ = dom::window().clear_timeout_with_handle(timer);
        preview_timer.set(0);
    }
    preview_token.set(preview_token.get().wrapping_add(1));
    route_preview.set(None);
    route_geometry.set(None);
}

#[allow(clippy::too_many_arguments)]
fn schedule_route_preview(
    route: RouteJson,
    style: String,
    route_preview: RwSignal<Option<RouteJson>>,
    route_preview_style: RwSignal<String>,
    route_geometry: RwSignal<Option<Vec<[f64; 2]>>>,
    route_preview_note: RwSignal<String>,
    route_preview_found: RwSignal<bool>,
    preview_token: Local<std::cell::Cell<u32>>,
    preview_timer: Local<std::cell::Cell<i32>>,
    hide_timer: Local<std::cell::Cell<i32>>,
) {
    if hover_none() {
        return;
    }
    let hide = hide_timer.get();
    if hide != 0 {
        let _ = dom::window().clear_timeout_with_handle(hide);
        hide_timer.set(0);
    }
    let previous = preview_timer.get();
    if previous != 0 {
        let _ = dom::window().clear_timeout_with_handle(previous);
    }
    let route_id = route.id.clone();
    let cb = Closure::once_into_js(move || {
        let token = preview_token.get().wrapping_add(1);
        preview_token.set(token);
        let fast = route.chosen_route.as_deref() == Some("fast");
        let distance = if fast { route.fast_distance_km } else { route.safe_distance_km };
        let title = if distance.is_some() {
            format!("{} · {}", if fast { "Rapide" } else { "Sécurisé" }, format_km(distance))
        } else {
            if fast { "Rapide".to_string() } else { "Sécurisé".to_string() }
        };
        let _ = title;
        route_preview_style.set(style);
        route_preview_note.set("Calcul du tracé…".into());
        route_preview_found.set(false);
        route_geometry.set(Some(vec![
            [route.start_lng, route.start_lat],
            [route.end_lng, route.end_lat],
        ]));
        route_preview.set(Some(route.clone()));
        let id = route_id.clone();
        spawn_local(async move {
            let url = format!("/stats/routes/{id}/geometry");
            match crate::api::get_json::<RouteGeometryJson>(&url).await {
                Ok(data) => {
                    if preview_token.get() != token {
                        return;
                    }
                    let coordinates = data.coordinates.unwrap_or_default();
                    let found = data.found && coordinates.len() >= 3;
                    route_preview_found.set(found);
                    route_preview_note.set(if found {
                        "Tracé de l’itinéraire.".into()
                    } else {
                        "Aucun tracé trouvé pour cet itinéraire.".into()
                    });
                    route_geometry.set(Some(coordinates));
                }
                Err(_) => {
                    if preview_token.get() == token {
                        route_preview_note.set("Impossible de charger l’aperçu.".into());
                    }
                }
            }
        });
    });
    let handle = dom::window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 220)
        .unwrap_or(0);
    preview_timer.set(handle);
}

fn schedule_hide_route_preview(
    route_preview: RwSignal<Option<RouteJson>>,
    route_geometry: RwSignal<Option<Vec<[f64; 2]>>>,
    preview_token: Local<std::cell::Cell<u32>>,
    preview_timer: Local<std::cell::Cell<i32>>,
    hide_timer: Local<std::cell::Cell<i32>>,
) {
    let previous = hide_timer.get();
    if previous != 0 {
        let _ = dom::window().clear_timeout_with_handle(previous);
    }
    let show_timer = preview_timer.get();
    if show_timer != 0 {
        let _ = dom::window().clear_timeout_with_handle(show_timer);
        preview_timer.set(0);
    }
    let cb = Closure::once_into_js(move || {
        hide_route_preview(route_preview, route_geometry, preview_token, preview_timer);
    });
    let handle = dom::window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 120)
        .unwrap_or(0);
    hide_timer.set(handle);
}


fn map_detail_padding(map: &JsValue) -> f64 {
    let Some(detail) = dom::document().get_element_by_id("usage-detail") else { return 0.0 };
    let hidden = js_sys::Reflect::get(&detail, &JsValue::from_str("hidden"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if hidden {
        return 0.0;
    }
    let detail_width = js_sys::Reflect::get(&detail, &JsValue::from_str("offsetWidth"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let panel = detail_width + 20.0;
    let container = crate::map::call(map, "getContainer", &[]);
    let map_width = js_sys::Reflect::get(&container, &JsValue::from_str("clientWidth"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if map_width > 0.0 {
        panel.min(map_width * 0.45)
    } else {
        panel
    }
}

fn focus_map_on_selection(map: &JsValue, selected: &Session, _related: &[Session], panel: f64) {
    let Some(lng) = selected.lng else { return };
    let Some(lat) = selected.lat else { return };
    let current_zoom = crate::map::call(map, "getZoom", &[])
        .as_f64()
        .unwrap_or(6.0);
    let center = js_sys::Array::of2(&JsValue::from_f64(lng), &JsValue::from_f64(lat));
    let padding = crate::map::js_obj(&[
        ("top", JsValue::from_f64(0.0)),
        ("right", JsValue::from_f64(0.0)),
        ("bottom", JsValue::from_f64(0.0)),
        ("left", JsValue::from_f64(panel)),
    ]);
    let opts = crate::map::js_obj(&[
        ("center", center.into()),
        ("zoom", JsValue::from_f64(current_zoom.max(12.0))),
        ("padding", padding),
        ("duration", JsValue::from_f64(700.0)),
    ]);
    crate::map::call(map, "flyTo", &[opts]);
}


fn update_query_param(key: &str, value: Option<&str>) {
    let href = dom::window().location().href().unwrap_or_default();
    if let Ok(url) = web_sys::Url::new(&href) {
        let params = url.search_params();
        match value {
            Some(value) => {
                let _ = params.set(key, value);
            }
            None => params.delete(key),
        }
        url.set_search(&params.to_string().as_string().unwrap_or_default());
        dom::replace_state(&url.href());
    }
}

#[component]
pub fn UsageApp() -> impl IntoView {
    let initial_filter = dom::search_param("window")
        .filter(|value| ["live", "24h", "7d", "all"].contains(&value.as_str()))
        .unwrap_or_else(|| "live".to_string());
    let initial_traffic_period = dom::search_param("period")
        .filter(|value| ["day", "week", "month"].contains(&value.as_str()))
        .unwrap_or_else(|| "day".to_string());
    let initial_platform_window = dom::search_param("platforms_window")
        .filter(|value| ["24h", "7d", "all"].contains(&value.as_str()))
        .unwrap_or_else(|| "24h".to_string());
    let filter = RwSignal::new(initial_filter);
    let platform_window = RwSignal::new(initial_platform_window);
    let map_note = RwSignal::new("Chargement…".to_string());
    let map_has_zones = RwSignal::new(true);
    let visitor_has_sessions = RwSignal::new(false);
    let sessions_resp = RwSignal::new(SessionsResponse::default());
    let traffic_period = RwSignal::new(initial_traffic_period);
    let traffic = RwSignal::new(TrafficResponse::default());
    let route_window = RwSignal::new("24h".to_string());
    let routes = RwSignal::new(RoutesResponse::default());
    let contrib_window = RwSignal::new("all".to_string());
    let contributions = RwSignal::new(ContributionsResponse::default());
    let selected_session = RwSignal::new(None::<Session>);
    let related_sessions = RwSignal::new(Vec::<Session>::new());
    let last_refresh_ok = RwSignal::new(true);
    let generated_at = RwSignal::new(String::new());
    let route_preview = RwSignal::new(None::<RouteJson>);
    let route_geometry = RwSignal::new(None::<Vec<[f64; 2]>>);
    let route_preview_style = RwSignal::new(String::new());
    let route_preview_note = RwSignal::new(String::new());
    let route_preview_found = RwSignal::new(false);
    let preview_token = Local::new(std::cell::Cell::new(0u32));
    let preview_timer = Local::new(std::cell::Cell::new(0i32));
    let preview_hide_timer = Local::new(std::cell::Cell::new(0i32));
    let preview_ready = RwSignal::new(false);
    let map_handle: Local<std::cell::RefCell<Option<JsValue>>> = Local::new(std::cell::RefCell::new(None));
    let preview_map: Local<std::cell::RefCell<Option<JsValue>>> = Local::new(std::cell::RefCell::new(None));
    let map_version = RwSignal::new(0u32);
    let last_focus_key = Local::new(std::cell::RefCell::new(String::new()));
    let map_loaded_version = RwSignal::new(0u32);
    let has_fit_bounds = Local::new(std::cell::Cell::new(false));

    // Pause du tracker dans les autres onglets.
    {
        set_stats_pause(true);
        let visibility = Closure::<dyn FnMut(JsValue)>::new(move |_| {
            let hidden = js_sys::Reflect::get(&dom::document(), &JsValue::from_str("hidden"))
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            set_stats_pause(!hidden);
        });
        let _ = dom::document().add_event_listener_with_callback("visibilitychange", visibility.as_ref().unchecked_ref());
        visibility.forget();
        let pagehide = Closure::<dyn FnMut(JsValue)>::new(move |_| set_stats_pause(false));
        let _ = dom::window().add_event_listener_with_callback("pagehide", pagehide.as_ref().unchecked_ref());
        pagehide.forget();
        let every = dom::set_interval(15_000, move || {
            let hidden = js_sys::Reflect::get(&dom::document(), &JsValue::from_str("hidden"))
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !hidden {
                set_stats_pause(true);
            }
        });
        on_cleanup(move || {
            set_stats_pause(false);
            dom::clear_interval(every);
        });
    }

    // Initialisation de la carte des sessions (avec nouvel essai si le DOM
    // n'est pas encore monté au premier passage de l'effet).
    fn init_usage_map(
        map_handle: Local<std::cell::RefCell<Option<JsValue>>>,
        map_version: RwSignal<u32>,
        map_loaded_version: RwSignal<u32>,
        attempts: u32,
    ) {
        if map_handle.borrow().is_some() {
            return;
        }
        let Some(container) = dom::document().get_element_by_id("usage-map") else {
            if attempts < 50 {
                dom::set_timeout(50, move || init_usage_map(map_handle, map_version, map_loaded_version, attempts + 1));
            }
            return;
        };
        let center = js_sys::Array::of2(&JsValue::from_f64(-73.57), &JsValue::from_f64(45.6));
        let options = crate::map::js_obj(&[
            ("container", container.into()),
            ("style", JsValue::from_str("/style.json")),
            ("center", center.into()),
            ("zoom", JsValue::from_f64(6.0)),
            ("minZoom", JsValue::from_f64(3.0)),
            ("maxZoom", JsValue::from_f64(17.0)),
            ("attributionControl", JsValue::FALSE),
        ]);
        if let Ok(map) = crate::map::construct("Map", &js_sys::Array::of1(&options)) {
            crate::map::install_missing_style_image_resolver(&map);
            let nav_options = crate::map::js_obj(&[("showCompass", JsValue::FALSE)]);
            if let Ok(nav) = crate::map::construct("NavigationControl", &js_sys::Array::of1(&nav_options)) {
                crate::map::call(&map, "addControl", &[nav, JsValue::from_str("top-right")]);
            }
            let attr_options = crate::map::js_obj(&[("compact", JsValue::TRUE)]);
            if let Ok(attr) = crate::map::construct("AttributionControl", &js_sys::Array::of1(&attr_options)) {
                crate::map::call(&map, "addControl", &[attr]);
            }
            let map_load = map.clone();
            let on_load = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                add_usage_layers(&map_load);
                map_loaded_version.update(|v| *v += 1);
            });
            crate::map::call(&map, "on", &[JsValue::from_str("load"), on_load.into_js_value()]);
            *map_handle.borrow_mut() = Some(map);
            map_version.update(|v| *v += 1);
        }
    }
    {
        Effect::new(move |_| {
            init_usage_map(map_handle, map_version, map_loaded_version, 0);
        });
    }

    let refresh_sessions = {
        let sessions_resp = sessions_resp;
        let generated_at = generated_at;
        let last_refresh_ok = last_refresh_ok;
        let map_handle = map_handle.clone();
        let map_note = map_note;
        let map_has_zones = map_has_zones;
        let has_fit_bounds = has_fit_bounds.clone();
        let map_loaded_version = map_loaded_version;
        move || {
            let filter_value = filter.get_untracked();
            let platform_value = platform_window.get_untracked();
            spawn_local(async move {
                let url = format!(
                    "/stats/sessions?window={filter_value}&platforms_window={platform_value}"
                );
                match crate::api::get_json::<SessionsResponse>(&url).await {
                    Ok(response) => {
                        let _ = map_loaded_version.get_untracked();
                        last_refresh_ok.set(true);
                        generated_at.set(response.generated_at.clone());
                        let now = dom::now_ms();
                        let mut features = Vec::new();
                        let mut coords: Vec<[f64; 2]> = Vec::new();
                        for session in &response.sessions {
                            if let (Some(lat), Some(lng)) = (session.lat, session.lng) {
                                let age_seconds = parse_time_ms(&session.last_seen)
                                    .map(|t| (now - t) / 1000.0)
                                    .unwrap_or(0.0);
                                features.push(serde_json::json!({
                                    "type": "Feature",
                                    "geometry": {"type": "Point", "coordinates": [lng, lat]},
                                    "properties": {
                                        "id": session.id,
                                        "live": session.live,
                                        "recent": session.live || age_seconds <= 24.0 * 3600.0,
                                        "page_views": session.page_views,
                                        "device": session.device.clone().unwrap_or_default(),
                                        "duration_seconds": session.duration_seconds,
                                    }
                                }));
                                coords.push([lng, lat]);
                            }
                        }
                        let count = features.len();
                        map_has_zones.set(count > 0);
                        map_note.set(if count == 0 {
                            "Aucune zone".to_string()
                        } else if count > 1 {
                            format!("{} zones", fmt_int_fr(count as i64))
                        } else {
                            "1 zone".to_string()
                        });
                        if let Some(map) = map_handle.borrow().as_ref() {
                            let source = crate::map::call(map, "getSource", &[JsValue::from_str("usage-sessions")]);
                            if !source.is_null() && !source.is_undefined() {
                                let data = serde_json::json!({"type": "FeatureCollection", "features": features});
                                crate::map::call(&source, "setData", &[crate::map::js_value(&data)]);
                            }
                            if !has_fit_bounds.get() && count > 0 {
                                if let Some(bounds) = crate::geo::bounds_for_coords(&coords) {
                                    let sw = js_sys::Array::of2(&JsValue::from_f64(bounds[0][0]), &JsValue::from_f64(bounds[0][1]));
                                    let ne = js_sys::Array::of2(&JsValue::from_f64(bounds[1][0]), &JsValue::from_f64(bounds[1][1]));
                                    let b = js_sys::Array::of2(&sw, &ne);
                                    let opts = crate::map::js_obj(&[
                                        ("padding", JsValue::from_f64(70.0)),
                                        ("maxZoom", JsValue::from_f64(10.0)),
                                        ("duration", JsValue::from_f64(0.0)),
                                    ]);
                                    crate::map::call(map, "fitBounds", &[b.into(), opts]);
                                    has_fit_bounds.set(true);
                                }
                            }
                        }
                        sessions_resp.set(response);
                    }
                    Err(_) => last_refresh_ok.set(false),
                }
            });
        }
    };

    let refresh_traffic = {
        let traffic = traffic;
        move || {
            let period = traffic_period.get_untracked();
            spawn_local(async move {
                if let Ok(response) = crate::api::get_json::<TrafficResponse>(&format!("/stats/traffic?period={period}")).await {
                    traffic.set(response);
                }
            });
        }
    };

    let refresh_routes = {
        let routes = routes;
        move || {
            let window = route_window.get_untracked();
            spawn_local(async move {
                if let Ok(response) = crate::api::get_json::<RoutesResponse>(&format!("/stats/routes?window={window}")).await {
                    routes.set(response);
                }
            });
        }
    };

    let refresh_contributions = {
        let contributions = contributions;
        move || {
            let window = contrib_window.get_untracked();
            spawn_local(async move {
                if let Ok(response) = crate::api::get_json::<ContributionsResponse>(&format!("/stats/contributions?window={window}")).await {
                    contributions.set(response);
                }
            });
        }
    };

    // Premier chargement + rafraîchissement périodique.
    {
        let refresh_sessions = refresh_sessions.clone();
        let refresh_traffic = refresh_traffic.clone();
        let refresh_routes = refresh_routes.clone();
        let refresh_contributions = refresh_contributions.clone();
        let refresh_sessions_fx = refresh_sessions.clone();
        let refresh_traffic_fx = refresh_traffic.clone();
        let refresh_routes_fx = refresh_routes.clone();
        let refresh_contributions_fx = refresh_contributions.clone();
        Effect::new(move |_| {
            refresh_sessions_fx();
            refresh_traffic_fx();
            refresh_routes_fx();
            refresh_contributions_fx();
        });
        let refresh_sessions_ready = refresh_sessions.clone();
        Effect::new(move |_| {
            if map_version.get() > 0 || map_loaded_version.get() > 0 {
                refresh_sessions_ready();
            }
        });
        Effect::new(move |_| {
            let _ = map_loaded_version.get();
            let selected = selected_session.get();
            let related = related_sessions.get();
            let mut source_sessions: Vec<Session> = related.clone();
            if let Some(sel) = &selected {
                if !source_sessions.iter().any(|s| s.id == sel.id) {
                    source_sessions.insert(0, sel.clone());
                }
            }
            if related.is_empty() {
                source_sessions = selected.iter().cloned().collect();
            }
            visitor_has_sessions.set(source_sessions.len() > 1);
            if let Some(map) = map_handle.borrow().as_ref() {
                let src = crate::map::call(map, "getSource", &[JsValue::from_str("usage-visitor-sessions")]);
                if !src.is_null() && !src.is_undefined() {
                    let selected_id = selected.as_ref().map(|s| s.id.clone());
                    let features: Vec<serde_json::Value> = source_sessions
                        .iter()
                        .filter_map(|session| {
                            let lat = session.lat?;
                            let lng = session.lng?;
                            Some(serde_json::json!({
                                "type": "Feature",
                                "geometry": {"type": "Point", "coordinates": [lng, lat]},
                                "properties": {"id": session.id, "selected": selected_id.as_deref() == Some(session.id.as_str())}
                            }))
                        })
                        .collect();
                    let data = serde_json::json!({"type": "FeatureCollection", "features": features});
                    crate::map::call(&src, "setData", &[crate::map::js_value(&data)]);
                }
                if let Some(current) = &selected {
                    let key = current.id.clone();
                    if *last_focus_key.borrow() != key {
                        *last_focus_key.borrow_mut() = key;
                        let map_clone = map.clone();
                        let selected_clone = current.clone();
                        let related_clone = related.clone();
                        // Attendre que le panneau de détail soit rendu pour
                        // connaître sa largeur avant de calculer le padding.
                        dom::set_timeout(0, move || {
                            let panel = map_detail_padding(&map_clone);
                            focus_map_on_selection(&map_clone, &selected_clone, &related_clone, panel);
                        });
                    }
                } else {
                    last_focus_key.borrow_mut().clear();
                }
            }
        });
        let tick = dom::set_interval(REFRESH_MS as i32, move || {
            refresh_sessions();
            refresh_traffic();
            refresh_routes();
            refresh_contributions();
        });
        on_cleanup(move || dom::clear_interval(tick));
    }

    let select_session = {
        let selected_session = selected_session;
        let related_sessions = related_sessions;
        move |session: Session| {
            let id = session.id.clone();
            selected_session.set(Some(session));
            related_sessions.set(Vec::new());
            spawn_local(async move {
                if let Ok(response) = crate::api::get_json::<VisitorResponse>(&format!("/stats/sessions/{id}/visitor")).await {
                    related_sessions.set(response.sessions);
                }
            });
        }
    };
    let select_session = Local::new(select_session);

    let stats_view = move || {
        let stats = sessions_resp.get().stats;
        let cards: Vec<(&str, &str, String, &str)> = vec![
            ("live", "En direct", fmt_int_fr(stats.live), "5 dernières minutes"),
            ("", "Sessions", fmt_int_fr(stats.sessions_24h), "Dernières 24 heures"),
            ("pages", "Pages vues", fmt_int_fr(stats.page_views_24h), "Dernières 24 heures"),
            ("actions", "Actions", fmt_int_fr(stats.actions_24h), "Dernières 24 heures"),
            ("", "Durée moyenne", format_duration(stats.avg_duration_seconds), "Sessions des 24 h"),
            ("", "Sessions totales", fmt_int_fr(stats.sessions_total), "Depuis le début"),
        ];
        view! {
            <section class="usage-stats" aria-label="Statistiques">
                {cards.into_iter().map(|(class, label, value, hint)| view! {
                    <article class=format!("usage-stat {class}")>
                        <span class="usage-stat-value">{value}</span>
                        <span class="usage-stat-label">{label}</span>
                        <span class="usage-stat-hint">{hint}</span>
                    </article>
                }).collect_view()}
            </section>
        }
    };

    let platforms_view = move || {
        let platforms = sessions_resp.get().stats.platforms;
        let period = platform_window.get();
        let period_label = match period.as_str() {
            "7d" => "des 7 derniers jours",
            "all" => "de tout l’historique",
            _ => "des 24 dernières heures",
        };
        let total_label = format!("Part des sessions {period_label}");
        let groups = [
            ("Appareil", platforms.device),
            ("Système d’exploitation", platforms.os),
            ("Navigateur", platforms.browser),
        ];
        let any = groups.iter().any(|(_, shares)| !shares.is_empty());
        view! {
            <section class="usage-platforms-card" aria-label="Plateformes">
                <div class="usage-traffic-head">
                    <div class="usage-traffic-title">
                        <h2>"Plateformes"</h2>
                        <span class="usage-traffic-total">{total_label}</span>
                    </div>
                    <div class="usage-segmented" role="group" aria-label="Période des plateformes">
                        {[("24h", "24 h"), ("7d", "7 jours"), ("all", "Tout")].into_iter().map(|(value, label)| view! {
                            <button type="button"
                                class=move || if platform_window.get() == value { "active" } else { "" }
                                on:click=move |_| {
                                    platform_window.set(value.to_string());
                                    update_query_param("platforms_window", if value == "24h" { None } else { Some(value) });
                                    refresh_sessions();
                                }>{label}</button>
                        }).collect_view()}
                    </div>
                </div>
                <div class="usage-platform-groups">
                    {if !any {
                        view! { <div class="usage-platforms-empty">{format!("Aucune session {period_label}.")}</div> }.into_any()
                    } else {
                        groups.into_iter().map(|(title, shares)| view! {
                            <div class="usage-platform-group">
                                <h3>{title}</h3>
                                <div class="usage-platform-list">
                                    {if shares.is_empty() {
                                        view! { <div class="usage-platforms-empty">"Aucune donnée."</div> }.into_any()
                                    } else {
                                        shares.into_iter().map(|share| {
                                            let percent = (share.percentage * 100.0).clamp(0.0, 100.0);
                                            let sessions_label = if share.sessions > 1 { "sessions" } else { "session" };
                                            view! {
                                                <div class="usage-platform-row">
                                                    <div class="usage-platform-head">
                                                        <span class="usage-platform-name">{platform_label(&share.platform)}</span>
                                                        <span class="usage-platform-value">{format!("{:.0} % · {} {sessions_label}", percent, fmt_int_fr(share.sessions))}</span>
                                                    </div>
                                                    <div class="usage-platform-bar" aria-hidden="true">
                                                        <span style=format!("width: {percent:.1}%")></span>
                                                    </div>
                                                </div>
                                            }
                                        }).collect_view().into_any()
                                    }}
                                </div>
                            </div>
                        }).collect_view().into_any()
                    }}
                </div>
            </section>
        }
    };

    let chart_view = move || {
        let data = traffic.get();
        let period = traffic_period.get();
        if data.buckets.is_empty() || data.totals.sessions == 0 {
            return view! { <div class="usage-chart" id="usage-chart"><div class="usage-chart-empty">"Aucune donnée sur cette période."</div></div> }.into_any();
        }
        let max_sessions = data.buckets.iter().map(|b| b.sessions).max().unwrap_or(1).max(1) as f64;
        let nice = nice_max(max_sessions);
        let width = 800.0;
        let height = 240.0;
        let margin_left = 44.0;
        let margin_right = 12.0;
        let margin_top = 14.0;
        let margin_bottom = 32.0;
        let chart_width = width - margin_left - margin_right;
        let chart_height = height - margin_top - margin_bottom;
        let count = data.buckets.len().max(1) as f64;
        let slot = chart_width / count;
        let bar_width = (slot * 0.68).min(44.0).max(2.0);
        let label_every = (data.buckets.len() as f64 / 8.0).ceil().max(1.0) as usize;
        let mut parts = String::new();
        for tick in 0..=4 {
            let value = nice * tick as f64 / 4.0;
            let y = margin_top + chart_height - (value / nice) * chart_height;
            parts.push_str(&format!(
                r#"<line class="usage-chart-grid" x1="{margin_left}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}"/><text class="usage-chart-axis" x="{:.1}" y="{:.1}" text-anchor="end">{}</text>"#,
                width - margin_right, margin_left - 6.0, y + 4.0, fmt_int_fr(value.round() as i64)
            ));
        }
        for (i, bucket) in data.buckets.iter().enumerate() {
            let x = margin_left + i as f64 * slot + (slot - bar_width) / 2.0;
            let bar_h = if bucket.sessions > 0 {
                ((bucket.sessions as f64 / nice) * chart_height).max(1.0)
            } else { 0.0 };
            let y = margin_top + chart_height - bar_h;
            let full = full_bucket_label(&bucket.bucket, &period);
            let label = label_bucket(&bucket.bucket, &period);
            parts.push_str(&format!(
                r#"<rect class="usage-chart-bar" x="{x:.1}" y="{y:.1}" width="{bar_width:.1}" height="{bar_h:.1}" rx="2" fill="rgb(37 99 235)"><title>{} : {} sessions, {} pages vues</title></rect>"#,
                full, fmt_int_fr(bucket.sessions), fmt_int_fr(bucket.page_views)
            ));
            if i % label_every == 0 {
                let label_x = margin_left + i as f64 * slot + slot / 2.0;
                parts.push_str(&format!(
                    r#"<text class="usage-chart-axis" x="{label_x:.1}" y="{:.1}" text-anchor="middle">{}</text>"#,
                    height - 10.0, label
                ));
            }
        }
        let svg = format!(r#"<svg viewBox="0 0 {width} {height}" role="img" aria-label="Trafic : {} sessions">{parts}</svg>"#, data.totals.sessions);
        view! { <div class="usage-chart" id="usage-chart" inner_html=svg></div> }.into_any()
    };

    let sessions_view = move || {
        let data = sessions_resp.get();
        let list = data.sessions;
        let select = select_session.clone();
        view! {
            <>
                <div id="usage-sessions-list" class="usage-sessions-list">
                    {if list.is_empty() {
                        view! { <div class="usage-empty-list">"Aucune session sur cette période."</div> }.into_any()
                    } else {
                        list.into_iter().map(|session| {
                            let select = select.clone();
                            let id = session.id.clone();
                            let is_selected = selected_session.get().as_ref().map(|s| s.id == id).unwrap_or(false);
                            let now = dom::now_ms();
                            let age_seconds = parse_time_ms(&session.last_seen).map(|t| (now - t) / 1000.0).unwrap_or(0.0);
                            let recent = age_seconds <= 24.0 * 3600.0;
                            let client = describe_client(session.device.as_deref(), session.browser.as_deref(), session.os.as_deref());
                            let place = session_place(session.default_view, session.city.as_deref(), session.lat, session.lng, session.zoom);
                            let class = format!("usage-session{}{}{}",
                                if session.live { " live" } else { "" },
                                if !session.live && recent { " recent" } else { "" },
                                if is_selected { " selected" } else { "" });
                            let exact = format_datetime_fr(&session.last_seen);
                            view! {
                                <button type="button" class=class
                                    on:click=move |_| select(session.clone())>
                                    <span class="usage-session-dot" aria-hidden="true"></span>
                                    <span class="usage-session-body">
                                        <span class="usage-session-top">
                                            <span class="usage-session-client">{client}</span>
                                            <span class="usage-session-ago" title=exact>{relative_time(&session.last_seen, now, parse_time_ms(&session.last_seen))}</span>
                                        </span>
                                        <span class="usage-session-meta">
                                            {format!("{} · {} page(s) · {place}", format_duration(session.duration_seconds), session.page_views)}
                                        </span>
                                    </span>
                                </button>
                            }
                        }).collect_view().into_any()
                    }}
                </div>
            </>
        }
    };

    let detail_view = move || {
        selected_session.get().map(|session| {
            let related = related_sessions.get();
            let select = select_session.clone();
            let live_badge = if session.live { "usage-badge live" } else { "usage-badge" };
            let live_label = if session.live { "En direct" } else { "Terminée" };
            let referrer = session.referrer.as_deref().and_then(|r| referrer_text(Some(r)));
            let source = source_label(&session.source, session.default_view, session.zoom).map(|s| s.to_string());
            let account = session_account_label(session.user_id.as_deref(), session.user_label.as_deref());
            let started = format_datetime_fr(&session.started_at);
            let last_seen = format_datetime_fr(&session.last_seen);
            let place = if session.default_view {
                format!("Vue par défaut · {}", position_text(session.lat, session.lng, session.zoom))
            } else if let Some(city) = &session.city {
                format!("{city} · {}", position_text(session.lat, session.lng, session.zoom))
            } else {
                position_text(session.lat, session.lng, session.zoom)
            };
            view! {
                <div id="usage-detail" class="usage-detail">
                    <div class="usage-detail-head">
                        <strong>{format!("Session {}", session.id.chars().take(8).collect::<String>())}</strong>
                        <span class=live_badge>{live_label}</span>
                        <button type="button" class="usage-detail-close" aria-label="Fermer le détail"
                            on:click=move |_| selected_session.set(None)>"✕"</button>
                    </div>
                    <dl>
                        <dt>"Commencée"</dt><dd>{started}</dd>
                        <dt>"Durée"</dt><dd>{format_duration(session.duration_seconds)}</dd>
                        <dt>"Dernière activité"</dt><dd title=last_seen.clone()>{relative_time(&session.last_seen, dom::now_ms(), parse_time_ms(&session.last_seen))}</dd>
                        <dt>"Pages vues"</dt><dd>{fmt_int_fr(session.page_views as i64)}</dd>
                        <dt>"Appareil"</dt><dd>{describe_client(session.device.as_deref(), session.browser.as_deref(), session.os.as_deref())}</dd>
                        {account.map(|label| view! { <><dt>"Compte"</dt><dd>{label}</dd></> })}
                        <dt>"Langue"</dt><dd>{session.language.clone().unwrap_or_else(|| "inconnue".into())}</dd>
                        <dt>"Lieu"</dt><dd>{place}</dd>
                        <dt>"Page"</dt><dd>{session.path.clone().unwrap_or_else(|| "inconnue".into())}</dd>
                        {referrer.map(|r| view! { <><dt>"Référent"</dt><dd>{r}</dd></> })}
                        {source.map(|s| view! { <><dt>"Source"</dt><dd>{s}</dd></> })}
                    </dl>
                    <div class="usage-related" id="usage-related">
                        {if related.is_empty() {
                            view! { <div class="usage-related-empty">"Aucune autre session regroupée pour ce visiteur."</div> }.into_any()
                        } else {
                            view! {
                                <div class="usage-related-list">
                                    {related.into_iter().map(|related_session| {
                                        let short: String = related_session.id.chars().take(8).collect();
                                        let live = related_session.live;
                                        let select = select.clone();
                                        view! {
                                            <div class=format!("usage-related-item{}", if live { " live" } else { "" })>
                                                <button type="button" class="usage-related-button"
                                                    on:click=move |_| select(related_session.clone())>
                                                    {format!("Session {short} · {} · {}", describe_client(related_session.device.as_deref(), related_session.browser.as_deref(), related_session.os.as_deref()), format_duration(related_session.duration_seconds))}
                                                </button>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }}
                    </div>
                </div>
            }
        })
    };

    // Effet de dessin de l'aperçu d'itinéraire (carte flottante).
    {
        let preview_map = preview_map.clone();
        Effect::new(move |_| {
            let route = route_preview.get();
            let geometry = route_geometry.get();
            if route.is_none() {
                return;
            }
            if preview_map.borrow().is_none() {
                let Some(container) = dom::document().get_element_by_id("usage-route-preview-map") else { return };
                let options = crate::map::js_obj(&[
                    ("container", container.into()),
                    ("style", JsValue::from_str("/style.json")),
                    ("center", JsValue::from(js_sys::Array::of2(&JsValue::from_f64(-73.57), &JsValue::from_f64(45.6)))),
                    ("zoom", JsValue::from_f64(8.0)),
                    ("interactive", JsValue::FALSE),
                    ("attributionControl", JsValue::FALSE),
                ]);
                if let Ok(map) = crate::map::construct("Map", &js_sys::Array::of1(&options)) {
                    crate::map::install_missing_style_image_resolver(&map);
                    let map_load = map.clone();
                    let on_load = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                        let empty = serde_json::json!({"type": "FeatureCollection", "features": []});
                        let source = crate::map::js_obj(&[
                            ("type", JsValue::from_str("geojson")),
                            ("data", crate::map::js_value(&empty)),
                        ]);
                        crate::map::call(&map_load, "addSource", &[JsValue::from_str("usage-preview-route"), source]);
                        let casing = serde_json::json!({
                            "id": "usage-preview-route-casing", "type": "line", "source": "usage-preview-route",
                            "filter": ["==", ["geometry-type"], "LineString"],
                            "layout": {"line-cap": "round", "line-join": "round"},
                            "paint": {"line-color": "#ffffff", "line-width": 9, "line-opacity": 0.9}
                        });
                        crate::map::call(&map_load, "addLayer", &[crate::map::js_value(&casing)]);
                        let line = serde_json::json!({
                            "id": "usage-preview-route-line", "type": "line", "source": "usage-preview-route",
                            "filter": ["==", ["geometry-type"], "LineString"],
                            "layout": {"line-cap": "round", "line-join": "round"},
                            "paint": {"line-color": "#2563eb", "line-width": 5, "line-opacity": 0.95}
                        });
                        crate::map::call(&map_load, "addLayer", &[crate::map::js_value(&line)]);
                        let points = serde_json::json!({
                            "id": "usage-preview-route-points", "type": "circle", "source": "usage-preview-route",
                            "filter": ["==", ["geometry-type"], "Point"],
                            "paint": {
                                "circle-radius": 6,
                                "circle-color": ["match", ["get", "role"], "start", "#dc2626", "end", "#2563eb", "#71717a"],
                                "circle-stroke-width": 2, "circle-stroke-color": "#ffffff"
                            }
                        });
                        crate::map::call(&map_load, "addLayer", &[crate::map::js_value(&points)]);
                        preview_ready.set(true);
                    });
                    crate::map::call(&map, "on", &[JsValue::from_str("load"), on_load.into_js_value()]);
                    *preview_map.borrow_mut() = Some(map);
                }
            }
            let map = preview_map.borrow().clone();
            if let (Some(map), Some(coords), true) = (map, geometry, preview_ready.get()) {
                let mut features = Vec::new();
                if route_preview_found.get() && coords.len() >= 2 {
                    features.push(serde_json::json!({
                        "type": "Feature", "properties": {},
                        "geometry": {"type": "LineString", "coordinates": coords}
                    }));
                }
                if let Some(first) = coords.first() {
                    features.push(serde_json::json!({
                        "type": "Feature", "properties": {"role": "start"},
                        "geometry": {"type": "Point", "coordinates": first}
                    }));
                }
                if let Some(last) = coords.last() {
                    features.push(serde_json::json!({
                        "type": "Feature", "properties": {"role": "end"},
                        "geometry": {"type": "Point", "coordinates": last}
                    }));
                }
                let data = serde_json::json!({"type": "FeatureCollection", "features": features});
                let src = crate::map::call(&map, "getSource", &[JsValue::from_str("usage-preview-route")]);
                if !src.is_null() && !src.is_undefined() {
                    crate::map::call(&src, "setData", &[crate::map::js_value(&data)]);
                }
                crate::map::call(&map, "resize", &[]);
                if let Some(bounds) = crate::geo::bounds_for_coords(&coords) {
                    let sw = js_sys::Array::of2(&JsValue::from_f64(bounds[0][0]), &JsValue::from_f64(bounds[0][1]));
                    let ne = js_sys::Array::of2(&JsValue::from_f64(bounds[1][0]), &JsValue::from_f64(bounds[1][1]));
                    let b = js_sys::Array::of2(&sw, &ne);
                    let opts = crate::map::js_obj(&[
                        ("padding", JsValue::from_f64(30.0)),
                        ("maxZoom", JsValue::from_f64(14.0)),
                        ("duration", JsValue::from_f64(0.0)),
                    ]);
                    crate::map::call(&map, "fitBounds", &[b.into(), opts]);
                }
            }
        });
    }

    let route_preview_view = move || {
        let route = route_preview.get();
        let title = route.as_ref().map(|route| {
            let fast = route.chosen_route.as_deref() == Some("fast");
            let distance = if fast { route.fast_distance_km } else { route.safe_distance_km };
            if distance.is_some() {
                format!("{} · {}", if fast { "Rapide" } else { "Sécurisé" }, format_km(distance))
            } else if fast {
                "Rapide".to_string()
            } else {
                "Sécurisé".to_string()
            }
        }).unwrap_or_default();
        let meta = route.as_ref().map(|route| {
            relative_time(&route.created_at, dom::now_ms(), parse_time_ms(&route.created_at))
        }).unwrap_or_default();
        view! {
            <div class="usage-route-preview"
                hidden=move || route_preview.get().is_none()
                aria-hidden=move || if route_preview.get().is_some() { "false" } else { "true" }
                style=move || route_preview_style.get()>
                <div class="usage-route-preview-head">
                    <strong id="usage-route-preview-title">{title}</strong>
                    <span id="usage-route-preview-meta" class="usage-route-preview-meta">{meta}</span>
                </div>
                <div id="usage-route-preview-map"></div>
                <div id="usage-route-preview-note" class="usage-route-preview-note usage-muted">
                    {move || route_preview_note.get()}
                </div>
            </div>
        }
    };

    let routes_view = move || {
        let data = routes.get();
        let stats = data.stats;
        view! {
            <>
                <div class="usage-mini-stats">
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.requests)}</strong>" demandes"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.followed)}</strong>" suivis"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.completed)}</strong>" terminés"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.abandoned)}</strong>" abandonnés"</span>
                </div>
                <div class="usage-table-wrap">
                    <table class="usage-table">
                        <thead>
                            <tr><th>"Date"</th><th>"Trajet"</th><th>"Distance"</th><th>"Type"</th><th>"Statut"</th><th>"Progression"</th></tr>
                        </thead>
                        <tbody>
                            {data.routes.clone().into_iter().map(|route| {
                                let created = route.created_at.clone();
                                let preview_route_enter = route.clone();
                                let preview_route_focus = route.clone();
                                let exact_date = format_datetime_fr(&route.created_at);
                                let date_label = relative_time(&route.created_at, dom::now_ms(), parse_time_ms(&route.created_at));
                                let same_city = route.start_city.is_some() && route.start_city == route.end_city;
                                let start_label = if same_city && route.start_place.is_some() {
                                    format!("{}, {}", route.start_place.clone().unwrap_or_default(), route.start_city.clone().unwrap_or_default())
                                } else {
                                    route.start_city.clone().unwrap_or_default()
                                };
                                let end_label = if same_city && route.end_place.is_some() {
                                    format!("{}, {}", route.end_place.clone().unwrap_or_default(), route.end_city.clone().unwrap_or_default())
                                } else {
                                    route.end_city.clone().unwrap_or_default()
                                };
                                let start = route_place(if start_label.is_empty() { None } else { Some(start_label.as_str()) }, Some(route.start_lat), Some(route.start_lng));
                                let end = route_place(if end_label.is_empty() { None } else { Some(end_label.as_str()) }, Some(route.end_lat), Some(route.end_lng));
                                let chosen_distance = match route.chosen_route.as_deref() {
                                    Some("safe") => route.safe_distance_km,
                                    Some("fast") => route.fast_distance_km,
                                    _ => None,
                                };
                                let distance = if let Some(d) = chosen_distance {
                                    format_km(Some(d))
                                } else {
                                    let parts: Vec<String> = [route.safe_distance_km, route.fast_distance_km]
                                        .into_iter().flatten().map(|d| format_km(Some(d))).collect();
                                    if parts.is_empty() { "—".into() } else { parts.join(" / ") }
                                };
                                let progress = (route.progress * 100.0).round().clamp(0.0, 100.0) as i32;
                                let status_class = match route.status.as_str() {
                                    "completed" | "abandoned" | "following" => format!("usage-badge {}", route.status),
                                    _ => "usage-badge".to_string(),
                                };
                                let device = [route.device.clone(), route.browser.clone(), route.os.clone()]
                                    .into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                                let _ = created;
                                view! {
                                    <tr class="usage-route-row" tabindex="0"
                                        on:mouseenter=move |ev: web_sys::MouseEvent| {
                                            let style = route_preview_position(&ev);
                                            schedule_route_preview(
                                                preview_route_enter.clone(), style, route_preview, route_preview_style,
                                                route_geometry, route_preview_note, route_preview_found,
                                                preview_token, preview_timer, preview_hide_timer,
                                            );
                                        }
                                        on:mouseleave=move |_| {
                                            schedule_hide_route_preview(
                                                route_preview, route_geometry, preview_token, preview_timer, preview_hide_timer,
                                            );
                                        }
                                        on:focusin=move |_| {
                                            schedule_route_preview(
                                                preview_route_focus.clone(), String::new(), route_preview, route_preview_style,
                                                route_geometry, route_preview_note, route_preview_found,
                                                preview_token, preview_timer, preview_hide_timer,
                                            );
                                        }
                                        on:focusout=move |_| {
                                            schedule_hide_route_preview(
                                                route_preview, route_geometry, preview_token, preview_timer, preview_hide_timer,
                                            );
                                        }>
                                        <td title=exact_date>{date_label}</td>
                                        <td>
                                            <span class="usage-route-trajet">{format!("{start} → {end}")}</span>
                                            {(!device.is_empty()).then(|| view! { <div class="usage-muted">{device}</div> })}
                                        </td>
                                        <td>{distance}</td>
                                        <td>{route_type_label(route.chosen_route.as_deref())}</td>
                                        <td><span class=status_class>{route_status_label(&route.status)}</span></td>
                                        <td>
                                            <div class="usage-progress">
                                                <span class="usage-progress-track"><span class="usage-progress-fill" style=format!("width:{progress}%")></span></span>
                                                <span>{format!("{progress} %")}</span>
                                            </div>
                                        </td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                    {data.routes.is_empty().then(|| view! { <div class="usage-empty-list">"Aucun itinéraire sur cette période."</div> })}
                </div>
            </>
        }
    };

    let contributions_view = move || {
        let data = contributions.get();
        let stats = data.stats;
        view! {
            <>
                <div class="usage-mini-stats">
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.reports)}</strong>" contributions"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.comments)}</strong>" commentaires"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.photos)}</strong>" photos"</span>
                    <span class="usage-mini-stat"><strong>{fmt_int_fr(stats.contributors)}</strong>" contributeurs"</span>
                </div>
                <div class="usage-contributors">
                    {data.top_contributors.into_iter().map(|contributor| view! {
                        <span class="usage-contributor">
                            <strong>{contributor.name}</strong>{format!(" {}", fmt_int_fr(contributor.contributions))}
                        </span>
                    }).collect_view()}
                </div>
                <div class="usage-contrib-list">
                    {if data.contributions.is_empty() {
                        view! { <div class="usage-empty-list">"Aucune contribution sur cette période."</div> }.into_any()
                    } else {
                        data.contributions.into_iter().map(|item| {
                            let score = score_label(item.score);
                            let detail = if item.kind == "comment" {
                                [item.comment.clone().unwrap_or_default(), if score != "—" { format!("Score {score}") } else { String::new() }]
                                    .into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
                            } else {
                                [item.label.clone().unwrap_or_else(|| "Signalement".into()), if score != "—" { format!("Score {score}") } else { String::new() }]
                                    .into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
                            };
                            let thumb = safe_image_url(item.photo_path_thumbnail.as_deref());
                            let exact_date = format_datetime_fr(&item.created_at);
                            let ago = relative_time(&item.created_at, dom::now_ms(), parse_time_ms(&item.created_at));
                            let kind_badge = if item.kind == "comment" { "Commentaire" } else { "Contribution" };
                            let link = format!("/?report={}", item.report_id);
                            view! {
                                <div class="usage-contrib-item">
                                    {thumb.map(|url| view! { <img class="usage-contrib-thumb" src=url alt="" loading="lazy" /> })}
                                    <div class="usage-contrib-body">
                                        <div class="usage-contrib-head">
                                            <span class="usage-badge">{kind_badge}</span>
                                            <strong>{item.user_name}</strong>
                                            <span class="usage-muted" title=exact_date>{ago}</span>
                                        </div>
                                        <div class="usage-contrib-text">{detail}</div>
                                        <a class="usage-contrib-link" href=link>"Voir sur la carte →"</a>
                                    </div>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                </div>
            </>
        }
    };

    view! {
        <div class="vi-usage">
            <header class="usage-topbar">
                <div>
                    <h1>"Usage de Vélo info"</h1>
                    <p class="usage-subtitle">
                        "Où les gens consultent la carte et combien de temps ils restent. Aucune adresse IP ni position GPS n'est enregistrée : seule la zone affichée sur la carte est conservée."
                    </p>
                </div>
                <div class="usage-topbar-actions">
                    <span class=move || format!("usage-refresh{}", if last_refresh_ok.get() { "" } else { " error" })>
                        <span class="usage-pulse" aria-hidden="true"></span>
                        <span>{move || {
                            let ts = generated_at.get();
                            let parsed = parse_time_ms(&ts);
                            if ts.is_empty() { "Mise à jour…".to_string() }
                            else { format!("Mise à jour {}", relative_time(&ts, dom::now_ms(), parsed)) }
                        }}</span>
                    </span>
                    <a class="usage-back" href="/">"← Retour à la carte"</a>
                </div>
            </header>

            {stats_view}
            {platforms_view}
            <section class="usage-traffic-card" aria-label="Trafic">
                <div class="usage-traffic-head">
                    <div class="usage-traffic-title">
                        <h2>"Trafic"</h2>
                        <span class="usage-traffic-total">
                            {move || {
                                let totals = traffic.get().totals;
                                if totals.sessions > 0 {
                                    format!("Sessions : {} · Pages vues : {}", fmt_int_fr(totals.sessions), fmt_int_fr(totals.page_views))
                                } else { String::new() }
                            }}
                        </span>
                    </div>
                    <div class="usage-segmented" role="group" aria-label="Granularité du trafic">
                        {[("day", "Par jour"), ("week", "Par semaine"), ("month", "Par mois")].into_iter().map(|(value, label)| view! {
                            <button type="button"
                                class=move || if traffic_period.get() == value { "active" } else { "" }
                                on:click=move |_| {
                                    traffic_period.set(value.to_string());
                                    update_query_param("period", if value == "day" { None } else { Some(value) });
                                    refresh_traffic();
                                }>{label}</button>
                        }).collect_view()}
                    </div>
                </div>
                {chart_view}
            </section>

            <div class="usage-layout">
                <section class="usage-map-card" aria-label="Carte des sessions">
                    <div class="usage-map-toolbar">
                        <div class="usage-segmented" role="group" aria-label="Période affichée">
                            {[("live", "En direct"), ("24h", "24 h"), ("7d", "7 jours"), ("all", "Tout")].into_iter().map(|(value, label)| view! {
                                <button type="button"
                                    class=move || if filter.get() == value { "active" } else { "" }
                                    on:click=move |_| {
                                        filter.set(value.to_string());
                                        selected_session.set(None);
                                        related_sessions.set(Vec::new());
                                        refresh_sessions();
                                    }>{label}</button>
                            }).collect_view()}
                        </div>
                        <span class="usage-map-note">{move || map_note.get()}</span>
                    </div>
                    <div class="usage-map-wrap">
                        <div id="usage-map"></div>
                        <div class="usage-empty" hidden=move || map_has_zones.get()>
                            {move || if filter.get() == "live" {
                                "Aucune session en direct. Les sessions historiques sont visibles avec « 24 h », « 7 jours » ou « Tout »."
                            } else {
                                "Aucune zone à afficher pour cette période."
                            }}
                        </div>
                        <div class="usage-legend" aria-hidden="true">
                            <span><i style="background: rgb(22 163 74)"></i>" En direct"</span>
                            <span><i style="background: rgb(37 99 235)"></i>" Moins de 24 h"</span>
                            <span><i style="background: rgb(148 163 184)"></i>" Plus ancien"</span>
                            <span hidden=move || !visitor_has_sessions.get()><i style="background: rgb(249 115 22)"></i>" Sessions du visiteur"</span>
                        </div>
                        {detail_view}
                    </div>
                </section>

                <aside class="usage-sessions-card" aria-label="Sessions">
                    <div class="usage-sessions-head">
                        <h2>"Sessions"</h2>
                        <span class="usage-sessions-count">{move || {
                            let count = sessions_resp.get().sessions.len();
                            if count == 0 { String::new() } else if count == 1 { "1 session".to_string() } else { format!("{} sessions", fmt_int_fr(count as i64)) }
                        }}</span>
                    </div>
                    {sessions_view}
                </aside>
            </div>

            <div class="usage-insights">
                <section class="usage-insight-card" aria-label="Itinéraires">
                    <div class="usage-insight-head">
                        <div class="usage-traffic-title">
                            <h2>"Itinéraires"</h2>
                            <span class="usage-traffic-total">{move || {
                                let stats = routes.get().stats;
                                if stats.requests > 0 {
                                    format!("{} suivis · {} terminés · {:.0} %", fmt_int_fr(stats.followed), fmt_int_fr(stats.completed), stats.completion_rate * 100.0)
                                } else { String::new() }
                            }}</span>
                        </div>
                        <div class="usage-segmented" role="group" aria-label="Période des itinéraires">
                            {[("24h", "24 h"), ("7d", "7 jours"), ("all", "Tout")].into_iter().map(|(value, label)| view! {
                                <button type="button"
                                    class=move || if route_window.get() == value { "active" } else { "" }
                                    on:click=move |_| {
                                        route_window.set(value.to_string());
                                        refresh_routes();
                                    }>{label}</button>
                            }).collect_view()}
                        </div>
                    </div>
                    {routes_view}
                </section>
                <section class="usage-insight-card" aria-label="Contributions">
                    <div class="usage-insight-head">
                        <div class="usage-traffic-title">
                            <h2>"Contributions"</h2>
                            <span class="usage-traffic-total">{move || {
                                let stats = contributions.get().stats;
                                if stats.reports > 0 || stats.comments > 0 {
                                    format!("{} contributions · {} commentaires", fmt_int_fr(stats.reports), fmt_int_fr(stats.comments))
                                } else { String::new() }
                            }}</span>
                        </div>
                        <div class="usage-segmented" role="group" aria-label="Période des contributions">
                            {[("24h", "24 h"), ("7d", "7 jours"), ("all", "Tout")].into_iter().map(|(value, label)| view! {
                                <button type="button"
                                    class=move || if contrib_window.get() == value { "active" } else { "" }
                                    on:click=move |_| {
                                        contrib_window.set(value.to_string());
                                        refresh_contributions();
                                    }>{label}</button>
                            }).collect_view()}
                        </div>
                    </div>
                    {contributions_view}
                </section>
            </div>
            {route_preview_view}
        </div>
    }
}
