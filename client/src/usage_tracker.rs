use crate::api;
use crate::dom;
use crate::usage_logic;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

const SESSION_KEY: &str = "vi_usage_session";
const VISITOR_KEY: &str = "vi_usage_visitor";
const LAST_ACTIVITY_KEY: &str = "vi_usage_last_activity";
const STATS_PAUSE_KEY: &str = "vi_usage_stats_pause";

pub struct UsageTracker {
    pub session_id: String,
    pub visitor_id: String,
    position: RefCell<Option<(f64, f64, Option<f64>)>>,
    last_map_move_sent: Cell<f64>,
    enabled: bool,
}

impl UsageTracker {
    pub fn new() -> Rc<Self> {
        let path = dom::pathname();
        let enabled = !usage_logic::is_stats_path(&path);
        let local = dom::local_storage();
        let now = dom::now_ms() as i64;
        if !enabled {
            return Rc::new(Self {
                session_id: String::new(),
                visitor_id: String::new(),
                position: RefCell::new(None),
                last_map_move_sent: Cell::new(0.0),
                enabled: false,
            });
        }
        let previous_activity = dom::storage_get(&local, LAST_ACTIVITY_KEY)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let stored_session = dom::storage_get(&local, SESSION_KEY);
        let session_id = if usage_logic::needs_new_session(stored_session.as_deref(), previous_activity, now) {
            let id = dom::random_uuid();
            dom::storage_set(&local, SESSION_KEY, &id);
            id
        } else {
            stored_session.unwrap_or_else(|| dom::random_uuid())
        };
        let visitor_id = match dom::storage_get(&local, VISITOR_KEY) {
            Some(v) if !v.is_empty() => v,
            _ => {
                let id = dom::random_uuid();
                dom::storage_set(&local, VISITOR_KEY, &id);
                id
            }
        };
        let position = dom::storage_get(&local, "position")
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|v| {
                let lat = v.get("lat")?.as_f64()?;
                let lng = v.get("lng")?.as_f64()?;
                if lat.is_finite() && lng.is_finite() {
                    Some((lat, lng, v.get("zoom").and_then(Value::as_f64).filter(|z| z.is_finite())))
                } else {
                    None
                }
            });
        Rc::new(Self {
            session_id,
            visitor_id,
            position: RefCell::new(position),
            last_map_move_sent: Cell::new(0.0),
            enabled: true,
        })
    }

    fn stats_pause_active(&self) -> bool {
        let local = dom::local_storage();
        let stamp = dom::storage_get(&local, STATS_PAUSE_KEY)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        usage_logic::stats_pause_active(stamp, dom::now_ms() as i64)
    }

    fn payload_for(&self, event: &str, extra: Value) -> Value {
        let window = dom::window();
        let navigator = window.navigator();
        let doc = dom::document();
        let position = *self.position.borrow();
        let screen = js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("screen"))
            .ok()
            .map(|screen| {
                (
                    js_sys::Reflect::get(&screen, &wasm_bindgen::JsValue::from_str("width"))
                        .ok()
                        .and_then(|v| v.as_f64())
                        .map(|v| v as i32),
                    js_sys::Reflect::get(&screen, &wasm_bindgen::JsValue::from_str("height"))
                        .ok()
                        .and_then(|v| v.as_f64())
                        .map(|v| v as i32),
                )
            })
            .unwrap_or((None, None));
        let referrer = doc.referrer();
        usage_logic::payload_for(
            &self.session_id,
            &self.visitor_id,
            event,
            &dom::pathname(),
            if referrer.is_empty() { None } else { Some(referrer.as_str()) },
            navigator.language().as_deref(),
            match (screen.0, screen.1) {
                (Some(w), Some(h)) => Some((w, h)),
                _ => None,
            },
            position,
            extra,
        )
    }

    fn send(&self, event: &str, extra: Value) {
        if !self.enabled || self.stats_pause_active() {
            return;
        }
        let local = dom::local_storage();
        dom::storage_set(&local, LAST_ACTIVITY_KEY, &dom::now_ms().to_string());
        let payload = self.payload_for(event, extra);
        let is_action = event == "action";
        spawn_local(async move {
            if !is_action && api::send_beacon("/stats/track", payload.clone()).await {
                return;
            }
            let _ = api::post_json_value("/stats/track", &payload).await;
        });
    }

    pub fn track_action(&self, action: &str) {
        self.send("action", json!({ "action": action }));
    }

    pub fn send_route_update(&self, event: &str, extra: Value) {
        if !self.enabled || self.stats_pause_active() {
            return;
        }
        let payload = json!({
            "session_id": self.session_id,
            "visitor_id": self.visitor_id,
            "event": event,
        });
        let mut payload = payload;
        if let (Some(obj), Some(extra_obj)) = (payload.as_object_mut(), extra.as_object()) {
            for (k, v) in extra_obj {
                obj.insert(k.clone(), v.clone());
            }
        }
        spawn_local(async move {
            if api::send_beacon("/stats/route", payload.clone()).await {
                return;
            }
            let _ = api::post_json_value("/stats/route", &payload).await;
        });
    }

    pub async fn route_request(
        &self,
        start_lat: f64,
        start_lng: f64,
        end_lat: f64,
        end_lng: f64,
        allow_ferry: Option<bool>,
    ) -> Option<String> {
        if !self.enabled || self.stats_pause_active() {
            return None;
        }
        let payload = usage_logic::route_request_payload(
            &self.session_id,
            &self.visitor_id,
            start_lat,
            start_lng,
            end_lat,
            end_lng,
            allow_ferry,
        );
        api::post_json_value("/stats/route", &payload)
            .await
            .ok()
            .and_then(|v| v.get("route_id").and_then(Value::as_str).map(str::to_string))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn route_update(
        &self,
        event: &str,
        route_id: Option<&str>,
        safe_distance_km: Option<f64>,
        fast_distance_km: Option<f64>,
        chosen_route: Option<&str>,
        progress: Option<f64>,
        remaining_km: Option<f64>,
    ) {
        self.send_route_update(
            event,
            json!({
                "route_id": route_id,
                "safe_distance_km": safe_distance_km,
                "fast_distance_km": fast_distance_km,
                "chosen_route": chosen_route,
                "progress": progress,
                "remaining_km": remaining_km,
            }),
        );
    }

    pub fn update_position(&self, lat: f64, lng: f64, zoom: Option<f64>) {
        let existing_zoom = self.position.borrow().and_then(|p| p.2);
        *self.position.borrow_mut() = Some((lat, lng, zoom.or(existing_zoom)));
        let now = dom::now_ms();
        if now - self.last_map_move_sent.get() >= usage_logic::MAP_MOVE_INTERVAL_MS as f64 {
            self.last_map_move_sent.set(now);
            self.send("map_move", json!({}));
        }
    }

    pub fn heartbeat(&self) {
        self.send("heartbeat", json!({}));
    }

    pub fn page_view(&self) {
        self.send("page_view", json!({}));
    }

    pub fn install_listeners(self: &Rc<Self>) {
        if !self.enabled {
            return;
        }
        let tracker = self.clone();
        let visibility = Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(move |_| {
            tracker.heartbeat();
        });
        if let Ok(doc) = dom::document().dyn_into::<web_sys::EventTarget>() {
            let _ = doc.add_event_listener_with_callback(
                "visibilitychange",
                visibility.as_ref().unchecked_ref(),
            );
        }
        visibility.forget();

        let tracker = self.clone();
        let pagehide = Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(move |_| {
            tracker.heartbeat();
        });
        let _ = dom::window().add_event_listener_with_callback(
            "pagehide",
            pagehide.as_ref().unchecked_ref(),
        );
        pagehide.forget();

        let tracker = self.clone();
        dom::set_interval(usage_logic::HEARTBEAT_MS as i32, move || {
            tracker.heartbeat();
        });

        self.page_view();
    }
}
