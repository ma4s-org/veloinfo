use crate::components;
use crate::dom::{self, GeoPosition};
use crate::geo::{create_buffer_polygon, LngLat};
use crate::map::{call, get, MapHandle};
use crate::models::*;
use crate::usage_tracker::UsageTracker;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;


/// Enveloppe locale pour les valeurs non `Send` (wasm mono-thread).
pub struct Local<T: 'static>(pub &'static T);

impl<T: 'static> Copy for Local<T> {}
impl<T: 'static> Clone for Local<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Local<T> {
    pub fn new(value: T) -> Self {
        Self(Box::leak(Box::new(value)))
    }
}

impl<T: 'static> std::ops::Deref for Local<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

unsafe impl<T: 'static> Send for Local<T> {}
unsafe impl<T: 'static> Sync for Local<T> {}

pub const MARKER_START: &str = "#f00";

#[derive(Clone, Debug, PartialEq)]
pub struct PointPanelState {
    pub name: String,
    pub coords: LngLat,
    pub road_work_ids: Vec<i64>,
    pub data: Option<PointData>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentPanelState {
    pub data: SegmentData,
    pub geometry_version: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RouteData {
    pub safe: Vec<[f64; 2]>,
    pub fast: Vec<[f64; 2]>,
    pub names_safe: Vec<Option<String>>,
    pub names_fast: Vec<Option<String>>,
    pub ferry: bool,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FollowData {
    pub route: String,
    pub route_index: usize,
    pub coordinates: Vec<Vec<[f64; 2]>>,
    pub route_names: Vec<Option<String>>,
    pub usage_route_id: Option<String>,
    pub usage_route_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RouteSearchState {
    pub allow_ferry: bool,
    pub explicit_start: Option<LngLat>,
    pub explicit_end: Option<LngLat>,
    pub manual_start: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplyTarget {
    pub report_id: i32,
    pub parent_comment_id: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Panel {
    Info,
    Layers,
    Point(PointPanelState),
    Segment(SegmentPanelState),
    SnowRemoval { ids: Vec<String>, coords: Option<LngLat> },
    RouteSearching(RouteSearchState),
    Route(RouteData),
    Follow(FollowData),
    ChangeStart,
    Reply(ReplyTarget),
}

pub struct AppState {
    pub panel: RwSignal<Panel>,
    pub report_overlay: RwSignal<Option<i32>>,
    pub info: RwSignal<Option<InfoPanelData>>,
    pub info_expanded: RwSignal<bool>,
    pub map_handle: Rc<RefCell<Option<MapHandle>>>,
    pub start_pos: RwSignal<Option<LngLat>>,
    pub end_pos: RwSignal<Option<LngLat>>,
    pub temp_start: RwSignal<bool>,
    pub last_position: RwSignal<Option<GeoPosition>>,
    pub speed: RwSignal<f64>,
    pub show_speed: RwSignal<bool>,
    pub change_start_destination: RwSignal<Option<LngLat>>,
    pub first_click: RwSignal<Option<LngLat>>,
    pub segment_start: RwSignal<Option<LngLat>>,
    pub is_reporting: RwSignal<bool>,
    pub reporting_segment: RwSignal<Option<LngLat>>,
    pub is_selecting: Rc<Cell<bool>>,
    pub sound_enabled: RwSignal<bool>,
    pub theme: RwSignal<String>,
    pub lightbox: RwSignal<Option<(Vec<Photo>, usize)>>,
    pub usage_route_id: RwSignal<Option<String>>,
    pub map_loaded: RwSignal<bool>,
    pub show_onboarding: RwSignal<bool>,
    pub install_dialog: RwSignal<Option<&'static str>>,
    pub menu_install_prompt_available: RwSignal<bool>,
    pub usage: Rc<UsageTracker>,
    pub geolocate_active: Rc<Cell<bool>>,
    pub follow_sound_visible: RwSignal<bool>,
}

impl AppState {
    pub fn new() -> Local<Self> {
        let sound_enabled = dom::get_cookie("sound_enabled").as_deref() == Some("1");
        let theme = if dom::prefers_dark() { "dark" } else { "light" };
        dom::set_theme(theme);
        let usage = UsageTracker::new();
        usage.install_listeners();
        Local::new(Self {
            panel: RwSignal::new(Panel::Info),
            report_overlay: RwSignal::new(None),
            info: RwSignal::new(None),
            info_expanded: RwSignal::new(false),
            map_handle: Rc::new(RefCell::new(None)),
            start_pos: RwSignal::new(None),
            end_pos: RwSignal::new(None),
            temp_start: RwSignal::new(false),
            last_position: RwSignal::new(None),
            speed: RwSignal::new(0.0),
            show_speed: RwSignal::new(false),
            change_start_destination: RwSignal::new(None),
            first_click: RwSignal::new(None),
            segment_start: RwSignal::new(None),
            is_reporting: RwSignal::new(false),
            reporting_segment: RwSignal::new(None),
            is_selecting: Rc::new(Cell::new(false)),
            sound_enabled: RwSignal::new(sound_enabled),
            theme: RwSignal::new(theme.to_string()),
            lightbox: RwSignal::new(None),
            usage_route_id: RwSignal::new(None),
            map_loaded: RwSignal::new(false),
            show_onboarding: RwSignal::new(false),
            install_dialog: RwSignal::new(None),
            menu_install_prompt_available: RwSignal::new(false),
            usage,
            geolocate_active: Rc::new(Cell::new(false)),
            follow_sound_visible: RwSignal::new(false),
        })
    }

    pub fn map(&self) -> Option<MapHandle> {
        self.map_handle.borrow().clone()
    }

    pub fn set_panel(&self, panel: Panel) {
        self.report_overlay.set(None);
        self.panel.set(panel);
    }

    pub fn update_position_state(&self, pos: GeoPosition) {
        let speed_kmh = pos.speed.unwrap_or(0.0) * 3.6;
        self.last_position.set(Some(pos));
        self.speed.set(speed_kmh);
        self.show_speed.set(speed_kmh > 0.0);
    }

    pub fn set_theme(&self, theme: &str) {
        let theme = if theme == "dark" { "dark" } else { "light" };
        self.theme.set(theme.to_string());
        dom::set_theme(theme);
        self.apply_map_theme();
    }

    pub fn apply_map_theme(&self) {
        let Some(map) = self.map() else { return };
        if !map.is_style_loaded() {
            return;
        }
        let dark = self.theme.get_untracked().as_str() == "dark";
        let set = |layer: &str, prop: &str, light: &str, dark_value: &str| {
            map.set_paint_property(
                layer,
                prop,
                JsValue::from_str(if dark { dark_value } else { light }),
            );
        };
        set("Background", "background-color", "hsl(30,25%,98%)", "#14171c");
        set("Ocean", "fill-color", "#aad3df", "#1b2631");
        for layer in ["Water", "Water_far", "River", "River_way", "River_far", "Waterway_other"] {
            set(layer, "fill-color", "hsl(187, 36%, 87%)", "#223545");
            set(layer, "line-color", "hsl(187,37%,87%)", "#2a4152");
        }
        set("Residential", "fill-color", "hsl(0, 0%, 94%)", "#1b1f26");
        set("Landcover", "fill-color", "hsl(96, 44%, 79%)", "#1d2620");
        set("Landcover_far", "fill-color", "hsl(96, 44%, 79%)", "#1d2620");
        set("Forest", "fill-color", "hsla(96, 44%, 79%, 0.15)", "rgba(46, 66, 52, 0.35)");
        set("Forest_far", "fill-color", "hsla(96, 44%, 79%, 0.15)", "rgba(46, 66, 52, 0.35)");
        set("Stadium", "fill-color", "hsl(86,57%,88%)", "#232a21");
        set("Stadium", "fill-outline-color", "hsl(85,26%,77%)", "#39442f");
        set("Building", "fill-color", "hsl(0,0%,92%)", "#13161c");
        set("Building top", "fill-color", "hsl(0, 0%, 92%)", "#16191f");
        set("Building top", "fill-outline-color", "hsl(0, 0%, 92%)", "#333d47");
        set("Road network", "line-color", "hsl(0, 0%, 100%)", "#2a3039");
        set("Road network outline", "line-color", "hsl(0, 0%, 60%)", "#0a0c0f");
        set("Path", "line-color", "hsl(0, 0%, 80%)", "#1f242b");
        set("Path outline", "line-color", "hsl(0, 0%, 100%)", "#1a1f26");
        set("Footway", "line-color", "hsl(0, 0%, 80%)", "#1f242b");
        set("Tunnel", "line-color", "hsl(0, 0%, 97%)", "#1a1f26");
        set("Tunnel path", "line-color", "hsl(0, 0%, 90%)", "#1f242b");
        set("Tunnel outline", "line-color", "hsl(0, 0%, 85%)", "#151920");
        set("Aeroway", "line-color", "hsl(0, 0%, 87%)", "#29303a");
        set("Railway", "line-color", "hsl(0, 0%, 80%)", "#2a3038");
        set("Railway dash", "line-color", "hsl(0, 0%, 100%)", "#454c55");
        set("Railway tunnel", "line-color", "hsl(0, 0%, 80%)", "#1b2027");
        set("Railway tunnel dash", "line-color", "hsl(0, 0%, 95%)", "#2b323c");
        set("Ferry", "line-color", "hsl(187,37%,66%)", "#324b5c");
        set("Country border", "line-color", "hsl(354, 33%, 88%)", "#8a8487");
        set("Other border", "line-color", "hsl(356, 32%, 83%)", "#6a6466");
        set("Other border dash", "line-color", "hsl(356, 32%, 83%)", "#6a6466");
        set("Disputed border", "line-color", "hsl(354, 33%, 88%)", "#8a8487");
        map.set_paint_property(
            "city_snow",
            "fill-opacity",
            JsValue::from_f64(if dark { 0.18 } else { 0.5 }),
        );
        for layer in [
            "Ocean labels", "Sea labels", "Lakeline labels", "River_name labels", "Road labels",
            "Village labels", "Town labels", "State labels", "City labels", "name",
        ] {
            set(layer, "text-color", "hsl(204, 11%, 47%)", "#c9d0d6");
            set(layer, "text-halo-color", "hsl(0,0%,100%)", "#12151a");
        }
    }

    pub fn notify_usage_position(&self) {
        if let Some(map) = self.map() {
            let center = map.get_center();
            self.usage.update_position(center.lat, center.lng, Some(map.get_zoom()));
        }
    }

    pub fn sync_map_url(&self) {
        let Some(map) = self.map() else { return };
        let center = map.get_center();
        let zoom = map.get_zoom();
        if let Ok(url) = js_sys::Reflect::get(&dom::window(), &JsValue::from_str("location"))
            .and_then(|loc| loc.dyn_into::<web_sys::Location>().map_err(|_| JsValue::NULL))
        {
            let href = url.href().unwrap_or_default();
            if let Ok(parsed) = web_sys::Url::new(&href) {
                let params = parsed.search_params();
                let _ = params.set("lat", &format!("{:.5}", center.lat));
                let _ = params.set("lng", &format!("{:.5}", center.lng));
                let _ = params.set("zoom", &format!("{:.2}", zoom));
                parsed.set_search(&params.to_string().as_string().unwrap_or_default());
                dom::replace_state(&parsed.href());
            }
        }
    }

    pub fn update_url_point(&self, lng: f64, lat: f64) {
        self.update_url_params(&[
            ("point_lng", format!("{lng:.6}")),
            ("point_lat", format!("{lat:.6}")),
        ]);
    }

    pub fn update_route_url(&self, start_lng: f64, start_lat: f64, end_lng: f64, end_lat: f64) {
        self.update_url_params(&[
            ("start_lng", format!("{start_lng:.6}")),
            ("start_lat", format!("{start_lat:.6}")),
            ("end_lng", format!("{end_lng:.6}")),
            ("end_lat", format!("{end_lat:.6}")),
        ]);
    }

    pub fn update_url_params(&self, updates: &[(&str, String)]) {
        let href = dom::window().location().href().unwrap_or_default();
        if let Ok(parsed) = web_sys::Url::new(&href) {
            let params = parsed.search_params();
            for (key, value) in updates {
                let _ = params.set(key, value);
            }
            parsed.set_search(&params.to_string().as_string().unwrap_or_default());
            dom::replace_state(&parsed.href());
        }
    }

    pub fn remove_url_params(&self, names: &[&str]) {
        let href = dom::window().location().href().unwrap_or_default();
        if let Ok(parsed) = web_sys::Url::new(&href) {
            let params = parsed.search_params();
            let mut changed = false;
            for name in names {
                if params.has(name) {
                    params.delete(name);
                    changed = true;
                }
            }
            if changed {
                parsed.set_search(&params.to_string().as_string().unwrap_or_default());
                dom::replace_state(&parsed.href());
            }
        }
    }

    pub fn set_start_marker(&self, pos: Option<LngLat>, temp: bool) {
        if let Some(map) = self.map() {
            let marker_pos = map.set_start_marker(pos, MARKER_START, temp);
            self.start_pos.set(marker_pos);
            self.temp_start.set(temp && pos.is_some());
        } else {
            self.start_pos.set(pos);
            self.temp_start.set(temp && pos.is_some());
        }
    }

    pub fn set_end_marker(&self, pos: Option<LngLat>) {
        if let Some(map) = self.map() {
            let marker_pos = map.set_end_marker(pos);
            self.end_pos.set(marker_pos);
        } else {
            self.end_pos.set(pos);
        }
    }

    pub fn move_end_marker(&self, pos: LngLat) {
        if let Some(map) = self.map() {
            map.move_end_marker(pos);
        }
        self.end_pos.set(Some(pos));
    }

    pub fn remove_start_marker(&self) {
        if let Some(map) = self.map() {
            map.remove_start_marker();
        }
        self.start_pos.set(None);
        self.temp_start.set(false);
    }

    pub fn remove_end_marker(&self) {
        if let Some(map) = self.map() {
            map.remove_end_marker();
        }
        self.end_pos.set(None);
    }

    pub fn set_markers(&self, start: LngLat, end: LngLat) {
        self.set_start_marker(Some(start), false);
        self.set_end_marker(Some(end));
    }

    pub async fn load_info(&self, expand: bool) {
        let Some(map) = self.map() else { return };
        let bounds = map.get_bounds();
        let url = format!(
            "/info_panel/up/{}/{}/{}/{}",
            bounds.sw.lng, bounds.sw.lat, bounds.ne.lng, bounds.ne.lat
        );
        if let Ok(mut data) = crate::api::get_json::<InfoPanelData>(&url).await {
            if data.contributions.is_empty() {
                data.arrow = None;
            }
            let all_disabled = !data.contributions.is_empty()
                && data.contributions.iter().all(|c| !c.enabled);
            let should_expand = expand
                || data.force_up
                || (data.arrow.as_deref() == Some("▼") && !all_disabled);
            self.info.set(Some(data));
            self.info_expanded.set(should_expand);
            if !matches!(self.panel.get_untracked(), Panel::Info) {
                self.set_panel(Panel::Info);
            }
        }
    }


    pub fn reload_report_tiles(&self) {
        if let Some(map) = self.map() {
            let url = format!("{}/report?t={}", dom::window().location().origin().unwrap_or_default(), dom::now_ms() as i64);
            map.set_source_url("report", &url);
        }
    }

    pub fn open_report(&self, report_id: i32) {
        self.report_overlay.set(Some(report_id));
    }

    pub fn open_reply(&self, report_id: i32, parent_comment_id: Option<i32>) {
        self.report_overlay.set(None);
        self.set_panel(Panel::Reply(ReplyTarget {
            report_id,
            parent_comment_id,
        }));
    }

    pub fn clear(&self) {
        self.remove_start_marker();
        self.remove_end_marker();
        self.first_click.set(None);
        self.segment_start.set(None);
        self.is_reporting.set(false);
        self.reporting_segment.set(None);
        if let Some(map) = self.map() {
            map.clear_selection_layers();
        }
        self.info_expanded.set(false);
        self.set_panel(Panel::Info);
        self.remove_url_params(&[
            "point_lng", "point_lat", "start_lng", "start_lat", "end_lng", "end_lat",
        ]);
    }

    pub fn start_route(&self, use_existing_start: bool) {
        self.usage.track_action("route");
        if let Some(end) = self.end_pos.get_untracked() {
            let existing = if use_existing_start
                && self.start_pos.get_untracked().is_some()
                && !self.temp_start.get_untracked()
            {
                self.start_pos.get_untracked()
            } else {
                None
            };
            if existing.is_some() {
                self.set_panel(Panel::RouteSearching(RouteSearchState {
                    allow_ferry: true,
                    explicit_start: existing,
                    explicit_end: Some(end),
                    manual_start: false,
                }));
                return;
            }
            if let Some(pos) = self.last_position.get_untracked() {
                let start = LngLat::new(pos.lng, pos.lat);
                self.set_start_marker(Some(start), false);
                self.set_panel(Panel::RouteSearching(RouteSearchState {
                    allow_ferry: true,
                    explicit_start: Some(start),
                    explicit_end: Some(self.end_pos.get_untracked().unwrap_or(end)),
                    manual_start: false,
                }));
                return;
            }
        }
        self.set_panel(Panel::RouteSearching(RouteSearchState {
            allow_ferry: true,
            explicit_start: None,
            explicit_end: self.end_pos.get_untracked(),
            manual_start: false,
        }));
    }

    pub fn show_point_panel(&self, lng: f64, lat: f64, name: &str, road_work_ids: Vec<i64>) {
        self.set_panel(Panel::Point(PointPanelState {
            name: name.to_string(),
            coords: LngLat::new(lng, lat),
            road_work_ids,
            data: None,
        }));
    }
}

fn point_feature_ids(features: &[JsValue], key: &str) -> Vec<i64> {
    let mut ids = Vec::new();
    for feature in features {
        let props = get(feature, "properties");
        let id = get(&props, key);
        if let Some(n) = id.as_f64() {
            let id = n as i64;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn snow_feature_ids(features: &[JsValue]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for feature in features {
        let props = get(feature, "properties");
        let city = get(&props, "city").as_string();
        let kind = get(&props, "kind").as_string();
        let snow_id = get(&props, "snow_id").as_f64().map(|v| v as i64);
        if let (Some(city), Some(kind), Some(snow_id)) = (city, kind, snow_id) {
            let key = format!("{city}:{kind}:{snow_id}");
            if !ids.contains(&key) {
                ids.push(key);
            }
        }
    }
    ids
}

pub async fn handle_map_click(state: Local<AppState>, event: JsValue) {
    let lng_lat = get(&event, "lngLat");
    let lng = get(&lng_lat, "lng").as_f64().unwrap_or(f64::NAN);
    let lat = get(&lng_lat, "lat").as_f64().unwrap_or(f64::NAN);
    if !lng.is_finite() || !lat.is_finite() {
        return;
    }
    let point = get(&event, "point");
    let x = get(&point, "x").as_f64().unwrap_or(0.0);
    let y = get(&point, "y").as_f64().unwrap_or(0.0);
    let Some(map) = state.map() else { return };

    let is_selecting_segment = matches!(state.panel.get_untracked(), Panel::Segment(_) | Panel::ChangeStart)
        || state.is_reporting.get_untracked()
        || (state.first_click.get_untracked().is_some() && !matches!(state.panel.get_untracked(), Panel::Point(_)));

    if !is_selecting_segment {
        // Priorité aux signalements.
        let report_layers = map.visible_layers(&[
            "report_photo_fan", "report_photo_single", "report_photo", "report_fill", "report",
        ]);
        if !report_layers.is_empty() {
            let features = map.query_rendered_features(x, y, &report_layers);
            let ids = point_feature_ids(&features, "report_id");
            if let Some(report_id) = ids.first() {
                state.open_report(*report_id as i32);
                return;
            }
        }
    }

    let road_work_ids = if is_selecting_segment {
        Vec::new()
    } else {
        let layers = map.visible_layers(&["road_work", "road_work_line", "road_work_point"]);
        if layers.is_empty() {
            Vec::new()
        } else {
            let features = map.query_rendered_features(x, y, &layers);
            point_feature_ids(&features, "id")
        }
    };

    if road_work_ids.is_empty() && !is_selecting_segment {
        let snow_layers = map.visible_layers(&[
            "snow_removal_in_progress", "snow_removal_planned", "snow_removal_fill", "snow_removal_light",
        ]);
        if !snow_layers.is_empty() {
            let features = map.query_rendered_features(x, y, &snow_layers);
            let ids = snow_feature_ids(&features);
            if !ids.is_empty() {
                state.set_panel(Panel::SnowRemoval {
                    ids,
                    coords: Some(LngLat::new(lng, lat)),
                });
                return;
            }
        }
    }

    select(state, LngLat::new(lng, lat), road_work_ids).await;
}

pub async fn select(state: Local<AppState>, click: LngLat, road_work_ids: Vec<i64>) {
    if state.is_selecting.get() {
        return;
    }
    state.is_selecting.set(true);
    let result = select_inner(state.clone(), click, road_work_ids).await;
    let _ = result;
    let zoom = state.map().map(|m| m.get_zoom()).unwrap_or(8.0);
    let delay = if zoom < 10.0 { 500 } else { 300 };
    let selecting = state.is_selecting.clone();
    dom::set_timeout(delay, move || selecting.set(false));
}

async fn select_inner(state: Local<AppState>, click: LngLat, road_work_ids: Vec<i64>) {
    // Nettoyer le marqueur de départ temporaire chargé depuis l'URL.
    if state.temp_start.get_untracked() {
        state.remove_start_marker();
    }

    // Mode « changer le point de départ ».
    if matches!(state.panel.get_untracked(), Panel::ChangeStart) {
        if let Some(destination) = state.change_start_destination.get_untracked() {
            state.set_markers(click, destination);
            state.change_start_destination.set(None);
            // Forcer un recalcul avec les marqueurs définis.
            state.set_panel(Panel::RouteSearching(RouteSearchState {
                allow_ferry: true,
                explicit_start: Some(click),
                explicit_end: Some(destination),
                manual_start: false,
            }));
            return;
        }
    }

    let existing_segment = matches!(state.panel.get_untracked(), Panel::Segment(_));
    let existing_point = matches!(state.panel.get_untracked(), Panel::Point(_));

    if existing_segment {
        let start = if state.is_reporting.get_untracked() {
            state.reporting_segment.get_untracked()
        } else {
            state.segment_start.get_untracked()
        };
        if let Some(start) = start {
            let url = format!(
                "/segment_between/{}/{}/{}/{}",
                start.lng, start.lat, click.lng, click.lat
            );
            if let Ok(json) = crate::api::get_value(&url).await {
                if let Some(geom_json) = json.get("geom_json").and_then(|v| v.as_str()) {
                    if let Some(map) = state.map() {
                        if let Ok(geom_value) = serde_json::from_str::<serde_json::Value>(geom_json) {
                            map.set_source_data("selected", &geom_value);
                        }
                    }
                    if let Panel::Segment(mut segment) = state.panel.get_untracked() {
                        segment.data.geom_json = geom_json.to_string();
                        segment.geometry_version += 1;
                        segment.data.fit_bounds = false;
                        state.set_panel(Panel::Segment(segment));
                    }
                }
            }
            state.update_url_point(click.lng, click.lat);
            if state.is_reporting.get_untracked() {
                state.is_reporting.set(false);
                state.reporting_segment.set(None);
            }
            state.segment_start.set(Some(start));
            state.first_click.set(None);
            return;
        }
    }

    if existing_point && !state.is_reporting.get_untracked() {
        state.move_end_marker(click);
        state.show_point_panel(click.lng, click.lat, "", road_work_ids);
        state.update_url_point(click.lng, click.lat);
        state.first_click.set(None);
        return;
    }

    if let Some(start) = state.first_click.get_untracked() {
        let buffer_meters = 10.0;
        let dist = ((click.lng - start.lng).powi(2) + (click.lat - start.lat).powi(2)).sqrt();
        let is_same_point = dist < 0.0001;
        let polygon = create_buffer_polygon(
            start.lng,
            start.lat,
            click.lng,
            click.lat,
            buffer_meters,
            is_same_point,
        );
        let selected_color = if state.is_reporting.get_untracked() { "#ff0000" } else { "#0000ff" };
        if let Some(map) = state.map() {
            let data = serde_json::json!({
                "type": "Feature",
                "properties": {},
                "geometry": polygon
            });
            if map.get_source("selected").is_null() || map.get_source("selected").is_undefined() {
                map.add_source_geojson("selected", &data);
            } else {
                map.set_source_data("selected", &data);
            }
            if !map.get_layer("selected") {
                map.add_layer(
                    &serde_json::json!({
                        "id": "selected",
                        "type": "fill",
                        "source": "selected",
                        "paint": {"fill-color": selected_color, "fill-opacity": 0.3, "fill-antialias": true}
                    }),
                    None,
                );
            } else {
                map.set_paint_property("selected", "fill-color", JsValue::from_str(selected_color));
            }
            if !map.get_layer("selected-outline") {
                map.add_layer(
                    &serde_json::json!({
                        "id": "selected-outline",
                        "type": "line",
                        "source": "selected",
                        "paint": {"line-color": selected_color, "line-width": 2}
                    }),
                    None,
                );
            } else {
                map.set_paint_property("selected-outline", "line-color", JsValue::from_str(selected_color));
            }
        }
        let user_name = crate::api::get_value("/user_name")
            .await
            .ok()
            .and_then(|v| v.get("user_name").and_then(|u| u.as_str()).map(str::to_string))
            .unwrap_or_default();
        let is_reporting = state.is_reporting.get_untracked();
        let data = SegmentData {
            way_ids: String::new(),
            score_circle: ScoreCircle { score: -1.0 },
            segment_name: if is_reporting { "Segment à signaler".into() } else { "Segment sélectionné".into() },
            name: if is_reporting { "Segment à signaler".into() } else { "Segment sélectionné".into() },
            edit: is_reporting,
            is_reporting,
            geom_json: polygon.to_string(),
            fit_bounds: false,
            user_name,
            martin_url: format!("{}/martin", dom::window().location().origin().unwrap_or_default()),
            ..Default::default()
        };
        state.set_panel(Panel::Segment(SegmentPanelState {
            data,
            geometry_version: 0,
        }));
        state.update_url_point(click.lng, click.lat);
        state.is_reporting.set(false);
        state.reporting_segment.set(None);
        state.segment_start.set(Some(start));
        state.first_click.set(None);
        return;
    }

    state.first_click.set(Some(click));
    state.move_end_marker(click);
    state.show_point_panel(click.lng, click.lat, "", road_work_ids);
    state.update_url_point(click.lng, click.lat);
}

pub fn setup_map(state: Local<AppState>) {
    let local = dom::local_storage();
    let stored = dom::storage_get(&local, "position")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let mut lng = stored
        .as_ref()
        .and_then(|v| v.get("lng").and_then(|x| x.as_f64()))
        .unwrap_or(-73.39899762303611);
    let mut lat = stored
        .as_ref()
        .and_then(|v| v.get("lat").and_then(|x| x.as_f64()))
        .unwrap_or(45.921066117828786);
    let mut zoom = stored
        .as_ref()
        .and_then(|v| v.get("zoom").and_then(|x| x.as_f64()))
        .unwrap_or(6.0);
    let params = dom::search_params();
    if let (Some(p_lat), Some(p_lng), Some(p_zoom)) = (
        params.get("lat").and_then(|v| v.parse::<f64>().ok()),
        params.get("lng").and_then(|v| v.parse::<f64>().ok()),
        params.get("zoom").and_then(|v| v.parse::<f64>().ok()),
    ) {
        lat = p_lat;
        lng = p_lng;
        zoom = p_zoom;
    }
    dom::storage_set(
        &local,
        "position",
        &serde_json::json!({"lng": lng, "lat": lat, "zoom": zoom}).to_string(),
    );

    let map = match MapHandle::new("map", LngLat::new(lng, lat), zoom) {
        Ok(map) => map,
        Err(error) => {
            web_sys::console::error_1(&JsValue::from_str(&format!("Carte: {error}")));
            return;
        }
    };
    *state.map_handle.borrow_mut() = Some(map.clone());
    state.notify_usage_position();
    state.sync_map_url();

    // Suivre les changements de thème clair/sombre du navigateur.
    {
        let win = dom::window();
        if let Ok(media) = js_sys::Reflect::get(&win, &JsValue::from_str("matchMedia")) {
            if let Ok(func) = media.dyn_into::<js_sys::Function>() {
                if let Ok(mql) = func.call1(&win, &JsValue::from_str("(prefers-color-scheme: dark)")) {
                    let state_theme = state.clone();
                    let listener = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
                        let matches = get(&ev, "matches").as_bool().unwrap_or(false);
                        state_theme.set_theme(if matches { "dark" } else { "light" });
                    });
                    let _ = call(
                        &mql,
                        "addEventListener",
                        &[JsValue::from_str("change"), listener.into_js_value()],
                    );
                }
            }
        }
    }

    state.apply_map_theme();

    // style.load
    {
        let params = dom::search_params();
        if !params.has("mercator") {
            map.on_style_load({
                let map = map.clone();
                move || map.set_projection_globe()
            });
        }
    }

    // moveend
    {
        let state = state.clone();
        map.on("moveend", move |_| {
            state.apply_map_theme();
            state.notify_usage_position();
        });
    }

    // Résolution des images de style manquantes (sprites + photos).
    map.set_missing_style_image_resolver();

    // Géolocalisation.
    {
        let state_clone = state.clone();
        call(
            &map.geolocate,
            "on",
            &[
                JsValue::from_str("trackuserlocationstart"),
                wasm_bindgen::closure::Closure::<dyn FnMut()>::new({
                    let active = state_clone.geolocate_active.clone();
                    move || active.set(true)
                })
                .into_js_value(),
            ],
        );
        let state_clone = state.clone();
        call(
            &map.geolocate,
            "on",
            &[
                JsValue::from_str("trackuserlocationend"),
                wasm_bindgen::closure::Closure::<dyn FnMut()>::new({
                    let active = state_clone.geolocate_active.clone();
                    move || active.set(false)
                })
                .into_js_value(),
            ],
        );
        let state_clone = state.clone();
        call(
            &map.geolocate,
            "on",
            &[
                JsValue::from_str("error"),
                wasm_bindgen::closure::Closure::<dyn FnMut()>::new({
                    let active = state_clone.geolocate_active.clone();
                    move || active.set(false)
                })
                .into_js_value(),
            ],
        );
        let state_clone = state.clone();
        call(
            &map.geolocate,
            "on",
            &[
                JsValue::from_str("geolocate"),
                wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(move |event| {
                    let coords = get(&event, "coords");
                    let lat = get(&coords, "latitude").as_f64().unwrap_or(f64::NAN);
                    let lng = get(&coords, "longitude").as_f64().unwrap_or(f64::NAN);
                    if lat.is_finite() && lng.is_finite() {
                        state_clone.update_position_state(GeoPosition {
                            lat,
                            lng,
                            accuracy: get(&coords, "accuracy").as_f64().unwrap_or(0.0),
                            speed: get(&coords, "speed").as_f64(),
                        });
                    }
                })
                .into_js_value(),
            ],
        );
    }

    // load
    {
        let state = state.clone();
        let map_for_load = map.clone();
        map.on("load", move |_| {
            state.map_loaded.set(true);
            state.apply_map_theme();
            state.notify_usage_position();
            let state_timer = state.clone();
            let map_timer = map_for_load.clone();
            dom::set_timeout(1000, move || {
                state_timer.apply_map_theme();
                let local = dom::local_storage();
                let layers: serde_json::Value = dom::storage_get(&local, "layers")
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or(serde_json::json!({}));
                for layer in ["bixi", "bike_parking", "bike_shop", "drinking_water", "bicycle_repair_station"] {
                    let visible = layers
                        .get(layer)
                        .and_then(|v| v.as_str())
                        .map(|v| v != "none")
                        .unwrap_or(true);
                    map_timer.set_layout_visibility(layer, visible);
                }
                let params = dom::search_params();
                if params.get("rv").as_deref() == Some("1") {
                    for layer in ["route_verte_with_infra", "route_verte_without_infra"] {
                        map_timer.set_layout_visibility(layer, true);
                    }
                    for layer in ["cycleway", "cycleway_crossing", "designated", "shared_lane"] {
                        map_timer.set_layout_visibility(layer, false);
                    }
                } else {
                    for layer in ["route_verte_with_infra", "route_verte_without_infra"] {
                        map_timer.set_layout_visibility(layer, false);
                    }
                }
            });
            let params = dom::search_params();
            if !params.has("start_lng") {
                let state_clone = state.clone();
                spawn_local(async move {
                    state_clone.load_info(false).await;
                });
            }
        });
    }

    // click
    {
        let state = state.clone();
        map.on("click", move |event| {
            let state = state.clone();
            spawn_local(async move {
                handle_map_click(state, event).await;
            });
        });
    }

    // move (débounce 1 s)
    {
        let state = state.clone();
        let map_for_move = map.clone();
        let timer: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
        map.on("move", move |_| {
            if let Some(existing) = timer.borrow_mut().take() {
                let _ = dom::window().clear_timeout_with_handle(existing);
            }
            let state = state.clone();
            let map = map_for_move.clone();
            let timer2 = timer.clone();
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                state.notify_usage_position();
                let center = map.get_center();
                let zoom = map.get_zoom();
                let local = dom::local_storage();
                dom::storage_set(
                    &local,
                    "position",
                    &serde_json::json!({"lng": center.lng, "lat": center.lat, "zoom": zoom}).to_string(),
                );
                state.sync_map_url();
                if matches!(state.panel.get_untracked(), Panel::Info)
                    && state.info_expanded.get_untracked()
                {
                    spawn_local(async move {
                        state.load_info(true).await;
                    });
                }
                let _ = timer2.borrow_mut().take();
            });
            let handle = dom::window()
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.unchecked_ref(),
                    1000,
                )
                .unwrap_or(0);
            *timer.borrow_mut() = Some(handle);
        });
    }

    // checkRouteParams (deep links).
    check_route_params(state.clone());
}

fn check_route_params(state: Local<AppState>) {
    let params = dom::search_params();
    if let (Some(start_lng), Some(start_lat), Some(end_lng), Some(end_lat)) = (
        params.get("start_lng").and_then(|v| v.parse::<f64>().ok()),
        params.get("start_lat").and_then(|v| v.parse::<f64>().ok()),
        params.get("end_lng").and_then(|v| v.parse::<f64>().ok()),
        params.get("end_lat").and_then(|v| v.parse::<f64>().ok()),
    ) {
        state.set_markers(LngLat::new(start_lng, start_lat), LngLat::new(end_lng, end_lat));
        state.set_panel(Panel::RouteSearching(RouteSearchState {
            allow_ferry: true,
            explicit_start: Some(LngLat::new(start_lng, start_lat)),
            explicit_end: Some(LngLat::new(end_lng, end_lat)),
            manual_start: false,
        }));
    } else if let (Some(point_lng), Some(point_lat)) = (
        params.get("point_lng").and_then(|v| v.parse::<f64>().ok()),
        params.get("point_lat").and_then(|v| v.parse::<f64>().ok()),
    ) {
        state.set_start_marker(Some(LngLat::new(point_lng, point_lat)), true);
        let state_clone = state.clone();
        spawn_local(async move {
            let url = format!("/point_panel_lng_lat/{point_lng}/{point_lat}");
            let data = crate::api::get_json::<PointData>(&url).await.ok();
            let name = data.as_ref().map(|d| d.name.clone()).unwrap_or_default();
            state_clone.set_panel(Panel::Point(PointPanelState {
                name,
                coords: LngLat::new(point_lng, point_lat),
                road_work_ids: Vec::new(),
                data,
            }));
        });
    } else if let Some(report_id) = params.get("report").and_then(|v| v.parse::<i32>().ok()) {
        let state_clone = state.clone();
        spawn_local(async move {
            let url = format!("/segment_panel/id/{report_id}");
            if let Ok(data) = crate::api::get_json::<SegmentData>(&url).await {
                if let Some(coords) = extract_geom_coords(&data.geom_json) {
                    if let Some(map) = state_clone.map() {
                        map.fit_coords(&coords, 80.0);
                    }
                }
            }
            state_clone.open_report(report_id);
        });
    }
}

#[component]
pub fn MapApp() -> impl IntoView {
    let state = AppState::new();
    provide_context(state.clone());

    // Initialisation de la carte après le montage du DOM.
    let state_init = state.clone();
    Effect::new(move |_| {
        if state_init.map_handle.borrow().is_none() {
            if dom::document().get_element_by_id("map").is_some() {
                setup_map(state_init.clone());
            } else {
                let state_retry = state_init.clone();
                dom::set_timeout(0, move || setup_map(state_retry.clone()));
            }
        }
    });

    let panel_view = move || match state.panel.get() {
        Panel::Info => view! { <components::panels::InfoPanel /> }.into_any(),
        Panel::Layers => view! { <components::panels::LayersPanel /> }.into_any(),
        Panel::Point(p) => view! { <components::panels::PointPanel panel_state=p /> }.into_any(),
        Panel::Segment(s) => view! { <components::segment::SegmentPanel panel_state=s /> }.into_any(),
        Panel::SnowRemoval { ids, coords } => {
            view! { <components::panels::SnowRemovalPanel ids=ids coords=coords /> }.into_any()
        }
        Panel::RouteSearching(r) => {
            view! { <components::route::RouteSearching panel_state=r /> }.into_any()
        }
        Panel::Route(r) => view! { <components::route::RoutePanel route=r /> }.into_any(),
        Panel::Follow(f) => view! { <components::route::FollowPanel follow=f /> }.into_any(),
        Panel::ChangeStart => view! { <components::route::ChangeStart /> }.into_any(),
        Panel::Reply(target) => {
            view! { <components::report::ReplyForm target=target /> }.into_any()
        }
    };

    let overlay_view = move || {
        state
            .report_overlay
            .get()
            .map(|report_id| view! { <components::report::ReportPanel report_id=report_id /> })
    };

    let lightbox_view = move || {
        state
            .lightbox
            .get()
            .map(|(photos, index)| view! { <components::report::Lightbox photos=photos index=index /> })
    };

    view! {
        <div id="map">
            <a rel="me" href="https://mastodon.social/@MartinNHamel"></a>
            <components::menu::SearchInput />
            <div id="info">
                {panel_view}
                {overlay_view}
            </div>
            <components::menu::Menu />
            <div id="buttons" style="position: absolute; top: calc(142px + env(safe-area-inset-top, 0px)); right: calc(6px + env(safe-area-inset-right, 0px)); padding: 4px; z-index: 10">
                <div id="layers_button" role="button" tabindex="0" title="Légende" aria-label="Légende"
                    on:click=move |_| state.set_panel(Panel::Layers)
                    on:keydown=move |ev| {
                        if ev.key() == "Enter" || ev.key() == " " {
                            ev.prevent_default();
                            state.set_panel(Panel::Layers);
                        }
                    }
                    style="border-radius: 0.375rem; border: 1px solid var(--vi-border, rgb(209 213 219)); cursor: pointer; background-color: var(--vi-surface, rgb(255 255 255)); line-height: 0;">
                    <img style="width: 29px; height: 29px; display: block; border-radius: 0.375rem;" src="/pub/layers.png" alt="" />
                </div>
                <div id="sound_button"
                    on:click=move |_| {
                        let enabled = !state.sound_enabled.get_untracked();
                        state.sound_enabled.set(enabled);
                        dom::set_cookie("sound_enabled", if enabled { "1" } else { "0" }, 31536000);
                        if enabled { dom::speak("Annonces vocales activées"); }
                    }
                    style=move || format!("border-radius: 0.375rem; border-width: 1px; border-color: rgb(209 213 219); margin-top: 4px; display: {}; justify-content: center; align-items: center; background-color: var(--vi-surface,white); width: 31px; height: 31px; cursor: pointer;",
                        if state.follow_sound_visible.get() { "flex" } else { "none" })>
                    <span id="sound_icon" style="font-size: 18px;">
                        {move || if state.sound_enabled.get() {
                            view! { <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#1a73e8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M19.07 4.93a10 10 0 0 1 0 14.14M15.54 8.46a5 5 0 0 1 0 7.07"></path></svg> }.into_any()
                        } else {
                            view! { <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#999" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><line x1="23" y1="9" x2="17" y2="15"></line><line x1="17" y1="9" x2="23" y2="15"></line></svg> }.into_any()
                        } }
                    </span>
                </div>
                <div id="speed_container"
                    style=move || format!("justify-content: center; align-items: center; width: 31px; height: 31px; background-color: var(--vi-surface,white); margin-top: 4px; padding: 4px; border-radius: 0.375rem; border-width: 1px; border-color: rgb(209 213 219); display: {};",
                        if state.show_speed.get() { "flex" } else { "none" })>
                    <div id="speed_value" style="font-size: 1.2em; font-weight: bold; justify-content: center; align-items: center;">
                        {move || format!("{:.0}", state.speed.get())}
                    </div>
                </div>
            </div>
            <components::menu::MobilizonEvents />
            <components::menu::Onboarding />
            {move || {
                let rv = dom::search_param("rv").as_deref() == Some("1");
                rv.then(|| view! { <components::route::RouteVerteSummary /> })
            }}
        </div>
        <components::menu::InstallBanner />
        {lightbox_view}
    }
}

#[component]
pub fn Root() -> impl IntoView {
    let app_kind = dom::document()
        .get_element_by_id("app")
        .and_then(|el| el.get_attribute("data-app"));
    match app_kind.as_deref() {
        Some("usage") => view! { <components::usage::UsageApp /> }.into_any(),
        _ => view! { <MapApp /> }.into_any(),
    }
}

pub fn mount() {
    let Some(root) = dom::document().get_element_by_id("app") else {
        return;
    };
    if let Ok(root) = root.dyn_into::<web_sys::HtmlElement>() {
        leptos::mount::mount_to(root, || view! { <Root /> }).forget();
    }
}
