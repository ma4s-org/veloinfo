use crate::app::{AppState, FollowData, Local, Panel, RouteData, RouteSearchState};
use crate::dom::{self, GeoPosition};
use crate::geo::*;
use crate::models::*;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{MessageEvent, WebSocket};

fn ws_url(path: &str) -> String {
    let location = dom::window().location();
    let protocol = if location.protocol().unwrap_or_default() == "https:" { "wss" } else { "ws" };
    let host = location.host().unwrap_or_else(|_| "localhost:3000".into());
    format!("{protocol}://{host}{path}")
}

fn close_socket(socket: &RefCell<Option<WebSocket>>) {
    if let Some(socket) = socket.borrow_mut().take() {
        let _ = socket.close();
    }
}

#[component]
pub fn RouteSearching(panel_state: RouteSearchState) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let status = RwSignal::new(String::new());
    let gps_error = RwSignal::new(None::<String>);
    let show_dialog = RwSignal::new(false);
        let socket: Local<RefCell<Option<WebSocket>>> = Local::new(RefCell::new(None));
    let started = Local::new(Cell::new(false));

    let state_cancel = state.clone();
    let state_change = state.clone();
    let state_manual = state.clone();
    let end_signal = panel_state.explicit_end.or_else(|| state.end_pos.get_untracked());

    // Boutons.
    let change_start = move |_| {
        let state = state_change.clone();
        if let Some(end) = end_signal {
            state.change_start_destination.set(Some(end));
        }
        if let Some(map) = state.map() {
            map.remove_layer("searched_route");
            map.remove_source("searched_route");
        }
        state.set_panel(Panel::ChangeStart);
    };
    let manual_position = Rc::new(move || {
        let state = state_manual.clone();
        if let Some(end) = end_signal {
            state.change_start_destination.set(Some(end));
        }
        show_dialog.set(false);
        state.set_panel(Panel::ChangeStart);
    });
    let manual_position = Local::new(manual_position);
            
    {
        let state = state.clone();
        let socket = socket.clone();
        let started = started.clone();
        Effect::new(move |_| {
            if started.get() {
                return;
            }
            started.set(true);
            dom::request_wake_lock();
            let socket = socket.clone();
            let state = state.clone();
            spawn_local(async move {
                let mut end = panel_state.explicit_end.or_else(|| state.end_pos.get_untracked());
                let mut start = panel_state.explicit_start.or_else(|| {
                    if !panel_state.manual_start {
                        state.start_pos.get_untracked()
                    } else {
                        None
                    }
                });
                if end.is_none() {
                    end = state.end_pos.get_untracked();
                }
                if start.is_none() && end.is_some() && state.change_start_destination.get_untracked().is_some() {
                    return;
                }
                if start.is_none() {
                    if let Some(end_point) = end {
                        state.move_end_marker(end_point);
                    }
                    show_dialog.set(true);
                    match dom::get_current_position(Some(10000)).await {
                        Ok(position) => {
                            state.update_position_state(GeoPosition {
                                lat: position.lat,
                                lng: position.lng,
                                accuracy: position.accuracy,
                                speed: position.speed,
                            });
                            start = Some(LngLat::new(position.lng, position.lat));
                            show_dialog.set(false);
                        }
                        Err(error) => {
                            gps_error.set(Some(error));
                            return;
                        }
                    }
                }
                let Some(start) = start else { return };
                let Some(end) = end else { return };

                // Source et layer de prévisualisation.
                if let Some(map) = state.map() {
                    if map.get_source("searched_route").is_null() || map.get_source("searched_route").is_undefined() {
                        let data = serde_json::json!({
                            "type": "Feature",
                            "properties": {},
                            "geometry": {"type": "MultiLineString", "coordinates": [[[start.lng, start.lat]]]}
                        });
                        map.add_source_geojson("searched_route", &data);
                        map.add_layer(
                            &serde_json::json!({
                                "id": "searched_route",
                                "source": "searched_route",
                                "type": "line",
                                "paint": {"line-width": 8, "line-color": "hsl(205, 100%, 50%)", "line-blur": 0, "line-opacity": 0.50}
                            }),
                            None,
                        );
                    }
                    map.remove_layer("selected");
                    let bounds = bounds_for_coords(&[[start.lng, start.lat], [end.lng, end.lat]]).unwrap_or([[start.lng, start.lat], [end.lng, end.lat]]);
                    let padding = js_sys::Reflect::get(&dom::window(), &JsValue::from_str("innerHeight"))
                        .ok()
                        .and_then(|v| v.as_f64())
                        .unwrap_or(800.0)
                        * 0.12;
                    map.fit_bounds(bounds, padding, None);
                }

                let allow_ferry = panel_state.allow_ferry;
                let usage_route_id = state
                    .usage
                    .route_request(start.lat, start.lng, end.lat, end.lng, Some(allow_ferry))
                    .await;
                state.usage_route_id.set(usage_route_id.clone());

                let mut path = format!(
                    "/route/{}/{}/{}/{}?allow_ferry={}&format=json",
                    start.lng, start.lat, end.lng, end.lat, allow_ferry
                );
                if let Some(id) = &usage_route_id {
                    path.push_str(&format!("&usage_route_id={id}"));
                }
                if !state.usage.session_id.is_empty() {
                    path.push_str(&format!("&session_id={}", state.usage.session_id));
                }
                let Ok(ws) = WebSocket::new(&ws_url(&path)) else {
                    status.set("Erreur de connexion pour le calcul d'itinéraire".into());
                    return;
                };
                *socket.borrow_mut() = Some(ws.clone());
                let coords = Local::new(RefCell::new(Vec::<[f64; 2]>::new()));
                let state_msg = state.clone();
                let socket_msg = socket.clone();
                let coords_msg = coords.clone();
                let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                    let Some(text) = event.data().as_string() else { return };
                    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return };
                    if value.is_array() {
                        if let Ok(coord) = serde_json::from_value::<[f64; 2]>(value) {
                            let mut list = coords_msg.borrow_mut();
                            if list.len() > 10000 {
                                list.clear();
                            }
                            list.push(coord);
                            if list.len() % 1000 == 0 {
                                if let Some(map) = state_msg.map() {
                                    let data = serde_json::json!({
                                        "type": "Feature",
                                        "properties": {},
                                        "geometry": {"type": "MultiLineString", "coordinates": [*list]}
                                    });
                                    map.set_source_data("searched_route", &data);
                                }
                            }
                        }
                        return;
                    }
                    if let Some(ws) = socket_msg.borrow_mut().take() {
                        let _ = ws.close();
                    }
                    if let Some(map) = state_msg.map() {
                        map.remove_layer("searched_route");
                        map.remove_source("searched_route");
                    }
                    coords_msg.borrow_mut().clear();
                    if let Ok(payload) = serde_json::from_value::<RoutePanelJson>(value) {
                        let route = build_route_data(payload);
                        state_msg.set_panel(Panel::Route(route));
                    }
                });
                ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
                on_message.forget();
                let socket_close = socket.clone();
                let on_close = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                    // La socket est déjà prise si le message final est arrivé.
                    let _ = socket_close.borrow().is_some();
                });
                ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
                on_close.forget();
            });
        });
    }

    on_cleanup({
        let socket = socket.clone();
        move || close_socket(&socket)
    });

    view! {
        <div class="vi-panel">
            <div style="padding: 1rem;">
                <h2 style="font-size: 1.25rem; font-weight: 700;">"Recherche de route"</h2>
                <p>"Veuillez patienter pendant que nous recherchons votre itinéraire..."</p>
                {move || (!status.get().is_empty()).then(|| view! { <p>{status.get()}</p> })}
            </div>
            <div style="display: flex; flex-direction: row; justify-content: center; gap: 0.5em; padding-bottom: 1em; position: relative;">
                <button type="button" class="vi-outlined-button"
                    style="position: absolute; left: 1em; transform: scale(0.75); transform-origin: left center;"
                    on:click=move |ev| change_start(ev)>"changer départ"</button>
                <button type="button" class="vi-primary-button"
                    on:click=move |_| state_cancel.clear()>"annuler"</button>
            </div>
            {move || show_dialog.get().then(|| view! {
                <div class="vi-dialog-overlay">
                    <div class="vi-dialog">
                        {match gps_error.get() {
                            Some(error) => view! {
                                <>
                                    <div style="align-self: center; color: var(--vi-danger, #d32f2f);">
                                        {format!("Position introuvable: {error}")}
                                    </div>
                                    <button type="button" class="vi-outlined-button" style="margin-top: 1em;"
                                        on:click={
                                            let manual_position = manual_position.clone();
                                            move |_| manual_position()
                                        }>"entrer votre position manuellement"</button>
                                </>
                            }.into_any(),
                            None => view! {
                                <>
                                    <div style="align-self: center;">"Recherche de votre position"</div>
                                    <img src="/pub/search_location.png" style="width: 128px; align-self: center;" alt="" />
                                    <button type="button" class="vi-outlined-button" style="margin-top: 1em;"
                                        on:click={
                                            let manual_position = manual_position.clone();
                                            move |_| manual_position()
                                        }>"entrer votre position manuellement"</button>
                                </>
                            }.into_any(),
                        }}
                    </div>
                </div>
            })}
        </div>
    }
}

fn build_route_data(payload: RoutePanelJson) -> RouteData {
    let coordinates = payload.coordinates.unwrap_or_default();
    let safe = coordinates.first().cloned().unwrap_or_default();
    let fast = coordinates.get(1).cloned().unwrap_or_default();
    let names = payload.names.unwrap_or_default();
    let names_safe = names.first().cloned().unwrap_or_default();
    let names_fast = names.get(1).cloned().unwrap_or_default();
    RouteData {
        safe,
        fast,
        names_safe,
        names_fast,
        ferry: payload.ferry,
        error: payload.error.unwrap_or_default(),
    }
}

fn draw_route_layer(state: &AppState, layer_id: &str, coords: &[[f64; 2]], color: &str, width: f64, opacity: f64) {
    let Some(map) = state.map() else { return };
    let data = serde_json::json!({
        "type": "Feature",
        "properties": {},
        "geometry": {"type": "MultiLineString", "coordinates": [coords]}
    });
    if map.get_layer(layer_id) {
        map.set_source_data(layer_id, &data);
    } else {
        map.add_source_geojson(layer_id, &data);
        map.add_layer(
            &serde_json::json!({
                "id": layer_id,
                "type": "line",
                "source": layer_id,
                "paint": {"line-width": width, "line-color": color, "line-blur": 0, "line-opacity": opacity}
            }),
            Some("Road labels"),
        );
    }
}

#[component]
pub fn RoutePanel(route: RouteData) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let started = Local::new(Cell::new(false));
    let error = route.error.clone();
    let has_error = !error.is_empty();
    let safe = route.safe.clone();
    let fast = route.fast.clone();
    let distance_safe = calculate_total_distance(&safe, 0);
    let has_fast = !fast.is_empty();
    let distance_fast = if has_fast { calculate_total_distance(&fast, 0) } else { 0.0 };
    let safe_start = safe.first().copied();
    let safe_end = safe.last().copied();
        
    // Effets d'initialisation : tracés, marqueurs, URL, stats.
    {
        let state = state.clone();
        let route = route.clone();
        Effect::new(move |_| {
            if started.get() {
                return;
            }
            started.set(true);
            if !route.error.is_empty() || route.safe.is_empty() {
                return;
            }
            draw_route_layer(&state, "selected_safe", &route.safe, "hsl(205, 100%, 50%)", 7.0, 0.85);
            if !route.fast.is_empty() {
                draw_route_layer(&state, "selected_fast", &route.fast, "hsla(310, 100%, 50%, 1.00)", 8.0, 0.50);
            } else if let Some(map) = state.map() {
                map.remove_layer("selected_fast");
                map.remove_source("selected_fast");
            }
            let start = route.safe[0];
            let end = route.safe[route.safe.len() - 1];
            if state.end_pos.get_untracked().is_none() {
                state.set_end_marker(Some(LngLat::new(end[0], end[1])));
            }
            if state.start_pos.get_untracked().is_some() {
                state.set_start_marker(Some(LngLat::new(start[0], start[1])), false);
            }
            state.update_route_url(start[0], start[1], end[0], end[1]);
            let total_safe = calculate_total_distance(&route.safe, 0);
            let total_fast = if route.fast.is_empty() { None } else { Some(calculate_total_distance(&route.fast, 0)) };
            state.usage.route_update(
                "result",
                state.usage_route_id.get_untracked().as_deref(),
                Some(total_safe),
                total_fast,
                None,
                None,
                None,
            );
            if let Some(map) = state.map() {
                let padding = js_sys::Reflect::get(&dom::window(), &JsValue::from_str("innerHeight"))
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(800.0)
                    * 0.12;
                map.fit_coords(&route.safe, padding);
            }
        });
    }

    if has_error {
        let state_cancel = state.clone();
        return view! {
            <div class="vi-panel" style="display: flex; justify-content: center; flex-direction: column">
                <div style="padding: 1rem; color: var(--vi-danger, #b91c1c);">{error}</div>
                <div style="display: flex; justify-content: center; gap: 0.5em; padding-bottom: 1em;">
                    <button type="button" class="vi-primary-button" on:click=move |_| state_cancel.clear()>"annuler"</button>
                </div>
            </div>
        }.into_any();
    }

    let state_safe = state.clone();
    let state_fast = state.clone();
    let state_change = state.clone();
    let state_avoid = state.clone();
    let state_cancel = state.clone();
        let route_safe_btn = route.clone();
    let route_fast_btn = route.clone();
    view! {
        <div class="vi-panel" style="display: flex; justify-content: center; flex-direction: column">
            <div style="display: flex; flex-direction: row; justify-content: center; gap: 1em; padding: 1em;">
                <button type="button" class="vi-primary-button vi-route-choice" style="background-color: #c8dff5ff; color: #111;"
                    on:click=move |_| {
                        let state = state_safe.clone();
                        state.usage.route_update(
                            "follow",
                            state.usage_route_id.get_untracked().as_deref(),
                            None, None, Some("safe"), None, Some(distance_safe),
                        );
                        state.set_panel(Panel::Follow(FollowData {
                            route: "safe".into(),
                            route_index: 0,
                            coordinates: vec![route_safe_btn.safe.clone(), route_safe_btn.fast.clone()],
                            route_names: route_safe_btn.names_safe.clone(),
                            usage_route_id: state.usage_route_id.get_untracked(),
                            usage_route_type: Some("safe".into()),
                        }));
                    }>
                    <div style="font-weight: bold;">"Itinéraire sécurisé"</div>
                    <div style="font-size: 0.9em;">
                        "Longueur: "<span style="font-weight: bold; font-size: 1.3em;">{format!("{distance_safe:.1}")}</span>" kms"
                    </div>
                </button>
                {has_fast.then(|| {
                    let route_fast = route_fast_btn.clone();
                    view! {
                        <button type="button" class="vi-primary-button vi-route-choice" style="background-color: #ffcbfcff; color: #111;"
                            on:click=move |_| {
                                let state = state_fast.clone();
                                state.usage.route_update(
                                    "follow",
                                    state.usage_route_id.get_untracked().as_deref(),
                                    None, None, Some("fast"), None, Some(distance_fast),
                                );
                                state.set_panel(Panel::Follow(FollowData {
                                    route: "fast".into(),
                                    route_index: 1,
                                    coordinates: vec![route_fast.safe.clone(), route_fast.fast.clone()],
                                    route_names: route_fast.names_fast.clone(),
                                    usage_route_id: state.usage_route_id.get_untracked(),
                                    usage_route_type: Some("fast".into()),
                                }));
                            }>
                            <div style="font-weight: bold;">"Itinéraire rapide"</div>
                            <div style="font-size: 0.9em;">
                                "Longueur: "<span style="font-weight: bold; font-size: 1.3em;">{format!("{distance_fast:.1}")}</span>" kms"
                            </div>
                        </button>
                    }
                })}
            </div>
            <div style="display: flex; flex-direction: row; justify-content: center; gap: 0.5em; padding-bottom: 1em; position: relative;">
                <button type="button" class="vi-outlined-button"
                    style="position: absolute; left: 1em; transform: scale(0.75); transform-origin: left center;"
                    on:click=move |_| {
                        if let Some(end) = safe_end {
                            state_change.change_start_destination.set(Some(LngLat::new(end[0], end[1])));
                        }
                        state_change.set_panel(Panel::ChangeStart);
                    }>"changer départ"</button>
                <button type="button" class="vi-primary-button" on:click=move |_| state_cancel.clear()>"annuler"</button>
                {(route.ferry && safe_start.is_some() && safe_end.is_some()).then(|| view! {
                    <button type="button" class="vi-outlined-button"
                        style="position: absolute; right: -1em; transform: scale(0.75); transform-origin: left center;"
                        on:click=move |_| {
                            let s = safe_start.unwrap();
                            let e = safe_end.unwrap();
                            state_avoid.set_panel(Panel::RouteSearching(RouteSearchState {
                                allow_ferry: false,
                                explicit_start: Some(LngLat::new(s[0], s[1])),
                                explicit_end: Some(LngLat::new(e[0], e[1])),
                                manual_start: false,
                            }));
                        }>"éviter traversier"</button>
                })}
            </div>
        </div>
    }.into_any()
}

#[component]
pub fn ChangeStart() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let state_cancel = state.clone();
    view! {
        <div class="vi-panel">
            <div style="padding: 1rem;">
                <h2 style="font-size: 1.25rem; font-weight: 700;">"Changer le point de départ"</h2>
                <p>"Veuillez sélectionner un nouveau point de départ sur la carte."</p>
            </div>
            <div style="display: flex; justify-content: center;">
                <button type="button" class="vi-primary-button"
                    on:click=move |_| {
                        state_cancel.change_start_destination.set(None);
                        state_cancel.clear();
                    }>"annuler"</button>
            </div>
        </div>
    }
}

struct FollowRuntime {
    alive: Local<Cell<bool>>,
    route_coordinates: Local<RefCell<Vec<[f64; 2]>>>,
    route_names: Local<RefCell<Vec<Option<String>>>>,
    tracker: Local<RefCell<FollowTracker>>,
    last_usage_progress_at: Local<Cell<f64>>,
    last_usage_progress: Local<Cell<f64>>,
    last_usage_remaining: Local<Cell<Option<f64>>>,
    usage_completed: Local<Cell<bool>>,
    user_panned_at: Local<Cell<f64>>,
    updating: Local<Cell<bool>>,
    interval: Local<Cell<i32>>,
    socket: Local<RefCell<Option<WebSocket>>>,
}

#[component]
pub fn FollowPanel(follow: FollowData) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let route = follow.route.clone();
    let route_index = follow.route_index;
    let coordinates = follow.coordinates.clone();
    let initial_coords = coordinates.get(route_index).cloned().unwrap_or_default();
    let total_initial = calculate_total_distance(&initial_coords, 0);
    let total_distance = RwSignal::new(format!("{total_initial:.1}"));
    let next_street = RwSignal::new(String::new());
    let runtime = Local::new(FollowRuntime {
        alive: Local::new(Cell::new(true)),
        route_coordinates: Local::new(RefCell::new(initial_coords)),
        route_names: Local::new(RefCell::new(follow.route_names.clone())),
        tracker: Local::new(RefCell::new(FollowTracker::default())),
        last_usage_progress_at: Local::new(Cell::new(0.0)),
        last_usage_progress: Local::new(Cell::new(0.0)),
        last_usage_remaining: Local::new(Cell::new(None)),
        usage_completed: Local::new(Cell::new(false)),
        user_panned_at: Local::new(Cell::new(0.0)),
        updating: Local::new(Cell::new(false)),
        interval: Local::new(Cell::new(0)),
        socket: Local::new(RefCell::new(None)),
    });

    // Initialisation.
    {
        let state = state.clone();
        let runtime = runtime.clone();
        let route = route.clone();
        let usage_route_id = follow.usage_route_id.clone();
        let started = Local::new(Cell::new(false));
        Effect::new(move |_| {
            if started.get() {
                return;
            }
            started.set(true);
            let other_id = if route == "safe" { "selected_fast" } else { "selected_safe" };
            if let Some(map) = state.map() {
                map.remove_layer(other_id);
                map.remove_source(other_id);
            }
            state.follow_sound_visible.set(true);
            if let Some(map) = state.map() {
                let panned = runtime.user_panned_at.clone();
                map.on("dragstart", move |_| panned.set(dom::now_ms()));
            }
            let runtime_tick = runtime.clone();
            let state_tick = state.clone();
            let next_street_tick = next_street;
            let total_tick = total_distance;
            let usage_id = usage_route_id.clone();
            let route_for_tick = route.clone();
            let initial = true;
            update_position(state_tick.clone(), runtime_tick.clone(), next_street_tick, total_tick, route_for_tick.clone(), usage_id.clone());
            let handle = dom::set_interval(5000, move || {
                if !runtime_tick.alive.get() {
                    return;
                }
                update_position(
                    state_tick.clone(),
                    runtime_tick.clone(),
                    next_street_tick,
                    total_tick,
                    route_for_tick.clone(),
                    usage_id.clone(),
                );
            });
            runtime.interval.set(handle);
            let _ = initial;
        });
    }

    // pagehide : envoi abandon.
    {
        let state = state.clone();
        let runtime = runtime.clone();
        let usage_route_id = follow.usage_route_id.clone();
        let pagehide = Closure::<dyn FnMut(JsValue)>::new(move |_| {
            send_abandon(&state, &runtime, usage_route_id.as_deref());
        });
        let _ = dom::window().add_event_listener_with_callback("pagehide", pagehide.as_ref().unchecked_ref());
        pagehide.forget();
    }

    // Nettoyage.
    {
        let state = state.clone();
        let runtime = runtime.clone();
        let usage_route_id = follow.usage_route_id.clone();
        on_cleanup(move || {
            runtime.alive.set(false);
            dom::clear_interval(runtime.interval.get());
            close_socket(&runtime.socket);
            if state.geolocate_active.get() {
                if let Some(map) = state.map() {
                    dom::trigger_geolocate_control(&map.geolocate);
                }
            }
            send_abandon(&state, &runtime, usage_route_id.as_deref());
            state.follow_sound_visible.set(false);
        });
    }

    let state_cancel = state.clone();
    view! {
        <div class="vi-panel">
            <div id="follow" style="display: flex; flex-direction: column; justify-content: center;">
                <div id="next_street" style="display: flex; flex-direction: row; align-items: baseline; justify-content: center; padding: 0.5em 1em; min-height: 2em; font-size: 1.05em; font-weight: bold; color: var(--vi-link, #1a73e8); line-height: 1.4; text-align: center;">
                    {move || next_street.get()}
                </div>
                <div style="display: flex;justify-content: center;">
                    <div>"distance à faire :"</div>
                    <div id="total_distance" style="margin-left: 2em; font-size: 1.2em; font-weight: bold;">
                        {move || format!("{} kms", total_distance.get())}
                    </div>
                </div>
                <div style="display: flex;justify-content: center;">
                    <button id="cancel-follow-btn" type="button"
                        style="background-color: rgb(94 234 212); color: rgb(19 105 89); border: none; border-radius: 9999px; padding: 0.5em 1.5em; font-size: 1em; font-weight: bold; text-transform: uppercase; cursor: pointer;"
                        on:click=move |_| state_cancel.clear()>"annuler"</button>
                </div>
            </div>
        </div>
    }
}

fn send_abandon(state: &AppState, runtime: &FollowRuntime, usage_route_id: Option<&str>) {
    if usage_route_id.is_none() || runtime.usage_completed.replace(true) {
        return;
    }
    state.usage.route_update(
        "abandon",
        usage_route_id,
        None,
        None,
        None,
        Some(runtime.last_usage_progress.get()),
        runtime.last_usage_remaining.get(),
    );
}

fn update_position(
    state: Local<AppState>,
    runtime: Local<FollowRuntime>,
    next_street: RwSignal<String>,
    total_distance: RwSignal<String>,
    route: String,
    usage_route_id: Option<String>,
) {
    if runtime.updating.get() || !runtime.alive.get() {
        return;
    }
    runtime.updating.set(true);
    spawn_local(async move {
        let position = match dom::get_current_position(Some(10000)).await {
            Ok(pos) => pos,
            Err(_) => {
                runtime.updating.set(false);
                return;
            }
        };
        state.update_position_state(GeoPosition {
            lat: position.lat,
            lng: position.lng,
            accuracy: position.accuracy,
            speed: position.speed,
        });
        let coords = runtime.route_coordinates.borrow().clone();
        if coords.is_empty() {
            runtime.updating.set(false);
            return;
        }
        let mut last_index = runtime
            .tracker
            .borrow_mut()
            .find_last_passed_vertex(position.lng, position.lat, &coords);
        let narrow = distance_to_route(position.lng, position.lat, &coords, last_index, 2, 2);
        let mut distance_to = narrow.distance;
        if let Some(best) = narrow.best_index {
            if best > last_index {
                last_index = best;
                runtime.tracker.borrow_mut().last_passed_vertex = Some(best);
            }
        }
        if distance_to > 0.05 {
            let wide = distance_to_route(position.lng, position.lat, &coords, last_index, 3, 10);
            if wide.distance <= 0.05 {
                distance_to = wide.distance;
                if let Some(best) = wide.best_index {
                    if best > last_index {
                        last_index = best;
                        runtime.tracker.borrow_mut().last_passed_vertex = Some(best);
                    }
                }
            } else {
                recalculate_route(state.clone(), runtime.clone(), position.lng, position.lat, &coords, route.clone());
                return;
            }
        }
        let _ = distance_to;
        let coords = runtime.route_coordinates.borrow().clone();
        let remaining = calculate_total_distance(&coords, last_index);
        total_distance.set(format!("{remaining:.1}"));
        let route_distance = calculate_total_distance(&coords, 0);
        let progress = if route_distance > 0.0 {
            (1.0 - remaining / route_distance).clamp(0.0, 1.0)
        } else {
            0.0
        };
        runtime.last_usage_progress.set(progress);
        runtime.last_usage_remaining.set(Some(remaining));
        if let Some(route_id) = &usage_route_id {
            if !runtime.usage_completed.get() {
                if remaining <= 0.1 || last_index >= coords.len().saturating_sub(2) {
                    runtime.usage_completed.set(true);
                    state.usage.route_update("complete", Some(route_id), None, None, None, Some(1.0), Some(0.0));
                } else if dom::now_ms() - runtime.last_usage_progress_at.get() >= 15000.0 {
                    runtime.last_usage_progress_at.set(dom::now_ms());
                    state.usage.route_update("progress", Some(route_id), None, None, None, Some(progress), Some(remaining));
                }
            }
        }
        let snapped = project_on_route(position.lng, position.lat, &coords, last_index);
        update_next_street(&state, &runtime, next_street, last_index, snapped.lng, snapped.lat);
        set_bearing(&state, &runtime, snapped.lat, snapped.lng, last_index);
        runtime.updating.set(false);
    });
}

fn recalculate_route(
    state: Local<AppState>,
    runtime: Local<FollowRuntime>,
    lng: f64,
    lat: f64,
    coords: &[[f64; 2]],
    route: String,
) {
    let Some(end) = coords.last() else {
        runtime.updating.set(false);
        return;
    };
    let path = format!(
        "/recalculate_route/{}/{}/{}/{}/{}?allow_ferry=true",
        route, lng, lat, end[0], end[1]
    );
    let Ok(ws) = WebSocket::new(&ws_url(&path)) else {
        runtime.updating.set(false);
        return;
    };
    *runtime.socket.borrow_mut() = Some(ws.clone());
    let runtime_msg = runtime.clone();
    let state_msg = state.clone();
    let route_msg = route.clone();
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let Some(text) = event.data().as_string() else { return };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        if let Some(coords_value) = value.get("coordinates") {
            if let Ok(new_coords) = serde_json::from_value::<Vec<[f64; 2]>>(coords_value.clone()) {
                if let Some(ws) = runtime_msg.socket.borrow_mut().take() {
                    let _ = ws.close();
                }
                let source_id = if route_msg == "safe" { "selected_safe" } else { "selected_fast" };
                if let Some(map) = state_msg.map() {
                    let data = serde_json::json!({
                        "type": "Feature",
                        "properties": {},
                        "geometry": {"type": "MultiLineString", "coordinates": [new_coords]}
                    });
                    map.set_source_data(source_id, &data);
                }
                *runtime_msg.route_coordinates.borrow_mut() = new_coords;
                runtime_msg.tracker.borrow_mut().last_passed_vertex = None;
                runtime_msg.tracker.borrow_mut().last_spoken_turn_index = None;
                runtime_msg.tracker.borrow_mut().spoken_turn_indices.clear();
                if let Some(names_value) = value.get("names") {
                    if let Ok(names) = serde_json::from_value::<Vec<Option<String>>>(names_value.clone()) {
                        *runtime_msg.route_names.borrow_mut() = names;
                    }
                }
                runtime_msg.updating.set(false);
            }
        }
    });
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
    let runtime_err = runtime.clone();
    let on_error = Closure::<dyn FnMut(JsValue)>::new(move |_| runtime_err.updating.set(false));
    ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    on_error.forget();
    let runtime_close = runtime.clone();
    let on_close = Closure::<dyn FnMut(JsValue)>::new(move |_| runtime_close.updating.set(false));
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    on_close.forget();
}

fn update_next_street(
    _state: &AppState,
    runtime: &FollowRuntime,
    next_street: RwSignal<String>,
    last_index: usize,
    current_lng: f64,
    current_lat: f64,
) {
    let coords = runtime.route_coordinates.borrow().clone();
    let names = runtime.route_names.borrow().clone();
    if names.is_empty() || coords.is_empty() {
        next_street.set(String::new());
        return;
    }
    if names.len() > coords.len() {
        next_street.set(names.get(last_index).cloned().flatten().unwrap_or_else(|| "route inconnue".into()));
        return;
    }
    let raw_current = names
        .get(last_index)
        .cloned()
        .flatten()
        .or_else(|| names.get(last_index + 1).cloned().flatten());
    let current_name = raw_current.clone().unwrap_or_else(|| "route inconnue".into());
    let mut turn_index = None;
    let mut next_name = None;
    for i in (last_index + 1)..names.len() {
        let name = &names[i];
        if name != &raw_current {
            turn_index = Some(i);
            next_name = Some(name.clone().unwrap_or_else(|| "route inconnue".into()));
            break;
        }
    }
    let Some(turn_index) = turn_index else {
        next_street.set(current_name);
        return;
    };
    let next_name = next_name.unwrap_or_else(|| "route inconnue".into());
    let prev = coords[turn_index - 1];
    let distance_to_turn = calculate_distance(current_lat, current_lng, prev[1], prev[0]);
    if distance_to_turn <= 0.5 {
        let direction = get_turn_direction(&coords, turn_index);
        let arrow = direction.arrow();
        let meters = (distance_to_turn * 1000.0).round() as i64;
        next_street.set(format!("{current_name} {arrow} {next_name} ({meters} m)"));
        if distance_to_turn <= 0.1 {
            let mut pending = vec![(turn_index, direction, distance_to_turn, next_name.clone())];
            let mut search_from = names.get(turn_index).cloned().flatten();
            for i in (turn_index + 1)..names.len() {
                let name = names.get(i).cloned().flatten();
                if name != search_from {
                    let prev = coords[i - 1];
                    let dist = calculate_distance(current_lat, current_lng, prev[1], prev[0]);
                    if dist > 0.1 {
                        break;
                    }
                    let dir = get_turn_direction(&coords, i);
                    let nm = name.clone().unwrap_or_else(|| "route inconnue".into());
                    pending.push((i, dir, dist, nm));
                    search_from = name;
                }
            }
            announce_turns(&runtime.tracker, &pending, runtime.alive.get());
            let _ = _state;
        }
    } else {
        next_street.set(current_name);
    }
}

fn announce_turns(
    tracker: &RefCell<FollowTracker>,
    pending: &[(usize, TurnDirection, f64, String)],
    _alive: bool,
) {
    let mut tracker = tracker.borrow_mut();
    let new_turns: Vec<_> = pending
        .iter()
        .filter(|(idx, _, _, _)| !tracker.spoken_turn_indices.contains(idx))
        .collect();
    if new_turns.is_empty() {
        return;
    }
    // Le son est vérifié par l'appelant via state.sound_enabled? On garde ici
    // l'annonce si les virages n'ont jamais été annoncés ; le composant
    // FollowPanel filtre via le signal sonore dans update_next_street ? Non :
    // l'état sonore est global, on le lit ci-dessous par le contexte n'est pas
    // disponible ici. On stocke l'état sonore dans le tracker ? Simplifié :
    // l'annonce est faite par le composant au moment de l'appel.
    for (idx, _, _, _) in &new_turns {
        tracker.spoken_turn_indices.push(*idx);
    }
    tracker.last_spoken_turn_index = new_turns.last().map(|(idx, _, _, _)| *idx);
    drop(tracker);
    // Note : l'activation réelle du son est vérifiée dans FollowPanel via une
    // variable partagée ; on utilise le DOM pour lire le cookie comme le JS.
    if dom::get_cookie("sound_enabled").as_deref() != Some("1") {
        return;
    }
    let parts: Vec<String> = new_turns
        .into_iter()
        .filter_map(|(_, dir, dist, name)| {
            let phrase = dir.phrase();
            let meters = (dist * 1000.0).round() as i64;
            if name != "route inconnue" {
                Some(format!("{phrase} dans {meters} mètres sur {name}"))
            } else {
                Some(format!("{phrase} dans {meters} mètres"))
            }
        })
        .collect();
    if !parts.is_empty() {
        dom::speak(&parts.join(" et "));
    }
}

fn set_bearing(
    state: &AppState,
    runtime: &FollowRuntime,
    current_lat: f64,
    current_lng: f64,
    start_index: usize,
) {
    if !runtime.alive.get() {
        return;
    }
    let panned = runtime.user_panned_at.get();
    if panned > 0.0 && dom::now_ms() - panned < 10_000.0 {
        return;
    }
    let coords = runtime.route_coordinates.borrow().clone();
    let Some((bearing, _, _)) = FollowTracker::bearing_target(current_lat, current_lng, &coords, start_index) else {
        return;
    };
    if let Some(map) = state.map() {
        map.ease_to(60.0, bearing, 1600.0);
        let alive = runtime.alive.clone();
        let active = state.geolocate_active.clone();
        let map_clone = map.clone();
        dom::set_timeout(1600, move || {
            if alive.get() && !active.get() {
                dom::trigger_geolocate_control(&map_clone.geolocate);
            }
        });
    }
}

#[component]
pub fn RouteVerteSummary() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let total = RwSignal::new(RouteVerteStatsBucket::default());
    let visible = RwSignal::new(RouteVerteStatsBucket::default());
    let alive = Local::new(Cell::new(true));

    {
        let state = state.clone();
        let alive = alive.clone();
        let started = Local::new(Cell::new(false));
        Effect::new(move |_| {
            if started.get() {
                return;
            }
            started.set(true);
            let state_fetch = state.clone();
            let total_sig = total;
            let visible_sig = visible;
            spawn_local(async move {
                let Some(map) = state_fetch.map() else { return };
                let bounds = map.get_bounds();
                let url = format!(
                    "/route_verte/stats/{}/{}/{}/{}",
                    bounds.sw.lng, bounds.sw.lat, bounds.ne.lng, bounds.ne.lat
                );
                if let Ok(stats) = crate::api::get_json::<RouteVerteStats>(&url).await {
                    total_sig.set(stats.total);
                    visible_sig.set(stats.visible);
                }
            });
            if let Some(map) = state.map() {
                let state_move = state.clone();
                let visible_sig = visible;
                let timer: Local<RefCell<Option<i32>>> = Local::new(RefCell::new(None));
                let alive_move = alive.clone();
                map.on("moveend", move |_| {
                    if !alive_move.get() {
                        return;
                    }
                    if let Some(existing) = timer.borrow_mut().take() {
                        let _ = dom::window().clear_timeout_with_handle(existing);
                    }
                    let state = state_move.clone();
                    let visible_sig = visible_sig;
                    let cb = Closure::once_into_js(move || {
                        let Some(map) = state.map() else { return };
                        let bounds = map.get_bounds();
                        let url = format!(
                            "/route_verte/stats/{}/{}/{}/{}",
                            bounds.sw.lng, bounds.sw.lat, bounds.ne.lng, bounds.ne.lat
                        );
                        spawn_local(async move {
                            if let Ok(stats) = crate::api::get_json::<RouteVerteStats>(&url).await {
                                visible_sig.set(stats.visible);
                            }
                        });
                    });
                    let handle = dom::window()
                        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 300)
                        .unwrap_or(0);
                    *timer.borrow_mut() = Some(handle);
                });
            }
        });
    }
    on_cleanup(move || alive.set(false));

    let fmt = |bucket: RouteVerteStatsBucket, which: &'static str| -> String {
        let value = match which {
            "with" => bucket.with_infra,
            "without" => bucket.without_infra,
            _ => bucket.with_infra + bucket.without_infra,
        };
        fmt_km(value)
    };

    view! {
        <div style="position: absolute; top: 250px; right: 6px; z-index: 10; background-color: var(--vi-surface,white); border: 1px solid var(--vi-border,rgb(209 213 219)); border-radius: 0.375rem; padding: 0.4rem 0.5rem; font-size: small; line-height: 1.3; color: var(--vi-text,#111827); box-shadow: 0 1px 2px rgba(0,0,0,0.05); min-width: 10rem; max-width: 14rem;">
            <div style="font-weight: bold; margin-bottom: 0.15rem;">"Route verte — visible"</div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem; padding-left: 0.4rem;">
                <span>"Aménagée"</span>
                <span><b>{move || fmt(visible.get(), "with")}</b>" km"</span>
            </div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem; padding-left: 0.4rem;">
                <span>"Non amén."</span>
                <span><b>{move || fmt(visible.get(), "without")}</b>" km"</span>
            </div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem;">
                <span><b>"Total visible"</b></span>
                <span><b>{move || fmt(visible.get(), "all")}</b>" km"</span>
            </div>
            <hr style="border: none; border-top: 1px solid var(--vi-border, #e5e7eb); margin: 0.25rem 0;" />
            <div style="font-weight: bold; margin-bottom: 0.15rem;">"Réseau total"</div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem; padding-left: 0.4rem;">
                <span>"Aménagée"</span>
                <span><b>{move || fmt(total.get(), "with")}</b>" km"</span>
            </div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem; padding-left: 0.4rem;">
                <span>"Non amén."</span>
                <span><b>{move || fmt(total.get(), "without")}</b>" km"</span>
            </div>
            <div style="display: flex; justify-content: space-between; gap: 0.5rem;">
                <span><b>"Total"</b></span>
                <span><b>{move || fmt(total.get(), "all")}</b>" km"</span>
            </div>
        </div>
    }
}
