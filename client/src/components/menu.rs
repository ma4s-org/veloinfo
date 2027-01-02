use crate::app::{AppState, Local, Panel, RouteSearchState};
use crate::dom::{self, PlatformOs};
use crate::geo::LngLat;
use crate::map::{self, call, get, js_obj};
use crate::models::*;
use leptos::prelude::*;
use std::cell::RefCell;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn SearchInput() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let query = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<SearchResult>::new());
    let shown_query = RwSignal::new(String::new());
    let recent = RwSignal::new(Vec::<RecentTarget>::new());
    let selected = RwSignal::new(-1i32);
    let results_open = RwSignal::new(false);
    let request_id = Local::new(RefCell::new(0u64));
    let timer = Local::new(RefCell::new(None::<i32>));

    // Historique des cibles récentes.
    {
        let recent = recent;
        Effect::new(move |_| {
            let local = dom::local_storage();
            if let Some(text) = dom::storage_get(&local, "recentTargets") {
                if let Ok(list) = serde_json::from_str::<Vec<RecentTarget>>(&text) {
                    recent.set(list);
                    return;
                }
                if let Ok(values) = serde_json::from_str::<Vec<serde_json::Value>>(&text) {
                    let mut upgraded = Vec::new();
                    for value in values {
                        if let Some(obj) = value.as_object() {
                            if let (Some(lng), Some(lat), Some(name)) = (
                                obj.get("lng").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_f64().map(|f| f.to_string()))),
                                obj.get("lat").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_f64().map(|f| f.to_string()))),
                                obj.get("name").and_then(|v| v.as_str()).map(str::to_string),
                            ) {
                                upgraded.push(RecentTarget { lng, lat, name });
                            }
                        }
                    }
                    dom::storage_set(&local, "recentTargets", &serde_json::to_string(&upgraded).unwrap_or_default());
                    recent.set(upgraded);
                }
            }
        });
    }

    let state_search = state.clone();
    let query_sig = query;
    let results_sig = results;
    let shown_query_sig = shown_query;
    let selected_sig = selected;
    let recent_sig = recent;
    let request_id_clone = request_id.clone();
    let do_search = move |text: String| {
        if text.is_empty() {
            results_sig.set(Vec::new());
            shown_query_sig.set(String::new());
            selected_sig.set(-1);
            return;
        }
        let state = state_search.clone();
        *request_id_clone.borrow_mut() += 1;
        let id = *request_id_clone.borrow();
        let request_id_check = request_id_clone.clone();
        spawn_local(async move {
            let Some(map) = state.map() else { return };
            let center = map.get_center();
            let body = format!(
                "query={}&lng={}&lat={}",
                url_encode(&text),
                center.lng,
                center.lat
            );
            if let Ok(value) = crate::api::post_form_urlencoded("/search", &body).await {
                if *request_id_check.borrow() != id {
                    return;
                }
                if let Ok(response) = serde_json::from_value::<SearchResponse>(value) {
                    results_sig.set(response.search_results);
                    shown_query_sig.set(text);
                    selected_sig.set(-1);
                }
            }
        });
    };
    let trigger_search = {
        let do_search = do_search.clone();
        let query_sig = query_sig;
        let timer = timer.clone();
        move || {
            if let Some(existing) = timer.borrow_mut().take() {
                let _ = dom::window().clear_timeout_with_handle(existing);
            }
            let text = query_sig.get_untracked();
            let do_search = do_search.clone();
            let cb = Closure::once_into_js(move || do_search(text));
            let handle = dom::window()
                .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 200)
                .unwrap_or(0);
            *timer.borrow_mut() = Some(handle);
        }
    };

    let state_result = state.clone();
    let results_for_key = results;
    let query_for_key = query;
    let selected_for_key = selected;
    let do_search_key = do_search.clone();

    let click_result = {
        let state = state_result.clone();
        let recent_sig = recent_sig;
        let query_sig = query_for_key;
        let results_sig = results_for_key;
        let shown_query_sig = shown_query_sig;
        let selected_sig = selected_for_key;
        move |result: SearchResult| {
            let lng = result.lng;
            let lat = result.lat;
            if !lng.is_finite() || !lat.is_finite() {
                return;
            }
            let target = RecentTarget {
                lng: format!("{lng}"),
                lat: format!("{lat}"),
                name: result.name.clone(),
            };
            let updated = push_recent_target(recent_sig.get_untracked(), target, 15);
            let local = dom::local_storage();
            dom::storage_set(&local, "recentTargets", &serde_json::to_string(&updated).unwrap_or_default());
            recent_sig.set(updated);
            results_sig.set(Vec::new());
            shown_query_sig.set(String::new());
            query_sig.set(String::new());
            selected_sig.set(-1);
            results_open.set(false);

            let change_start = matches!(state.panel.get_untracked(), Panel::ChangeStart);
            if change_start {
                let destination = state
                    .change_start_destination
                    .get_untracked()
                    .or_else(|| state.end_pos.get_untracked());
                let Some(destination) = destination else { return };
                let start = LngLat::new(lng, lat);
                state.set_markers(start, destination);
                state.change_start_destination.set(None);
                if let Some(map) = state.map() {
                    map.remove_layer("searched_route");
                    map.remove_source("searched_route");
                    map.fly_to(start);
                }
                state.set_panel(Panel::RouteSearching(RouteSearchState {
                    allow_ferry: true,
                    explicit_start: Some(start),
                    explicit_end: Some(destination),
                    manual_start: false,
                }));
                return;
            }
            state.remove_start_marker();
            state.remove_end_marker();
            let pos = LngLat::new(lng, lat);
            state.set_end_marker(Some(pos));
            state.update_url_point(lng, lat);
            let state_clone = state.clone();
            spawn_local(async move {
                let url = format!("/point_panel_lng_lat/{lng}/{lat}");
                let data = crate::api::get_json::<PointData>(&url).await.ok();
                let name = data.as_ref().map(|d| d.name.clone()).unwrap_or_default();
                state_clone.set_panel(Panel::Point(crate::app::PointPanelState {
                    name,
                    coords: pos,
                    road_work_ids: Vec::new(),
                    data,
                }));
                if let Some(map) = state_clone.map() {
                    map.fly_to(pos);
                }
            });
        }
    };

    let click_result = Local::new(click_result);
    let click_result_key = click_result.clone();

    view! {
        <div id="search">
            <div id="top">
                <form on:submit=move |ev| ev.prevent_default()>
                    <input id="query" name="query" type="search" placeholder="Rechercher"
                        autocomplete="off"
                        prop:value=move || query.get()
                        on:input=move |ev| {
                            query.set(event_target_value(&ev));
                            selected.set(-1);
                            results_open.set(true);
                            trigger_search();
                        }
                        on:click=move |_| {
                            results_open.set(true);
                            trigger_search();
                        }
                        on:focusout=move |_| {
                            let query = query_for_key;
                            let results_sig = results_for_key;
                            let shown_query_sig = shown_query;
                            let selected_sig = selected;
                            dom::set_timeout(250, move || {
                                results_sig.set(Vec::new());
                                shown_query_sig.set(String::new());
                                query.set(String::new());
                                selected_sig.set(-1);
                                results_open.set(false);
                            });
                        }
                        on:keydown=move |ev| {
                            let key = ev.key();
                            let len = results_for_key.get_untracked().len() as i32;
                            if key == "ArrowDown" {
                                ev.prevent_default();
                                let next = (selected_for_key.get_untracked() + 1).min(len - 1);
                                selected_for_key.set(next);
                            } else if key == "ArrowUp" {
                                ev.prevent_default();
                                let next = (selected_for_key.get_untracked() - 1).max(-1);
                                selected_for_key.set(next);
                            } else if key == "Enter" {
                                ev.prevent_default();
                                let current = selected_for_key.get_untracked();
                                if current >= 0 && (current as usize) < results_for_key.get_untracked().len() {
                                    let result = results_for_key.get_untracked()[current as usize].clone();
                                    (click_result_key)(result);
                                } else {
                                    let text = query_for_key.get_untracked();
                                    do_search_key(text);
                                }
                                results_for_key.set(Vec::new());
                            } else {
                                selected_for_key.set(-1);
                            }
                        } />
                </form>
                <div id="search_results" style="background-color: var(--vi-surface,rgb(255 255 255)); display: flex; flex-direction: column; justify-content: center;">
                    {move || {
                        if !results_open.get() {
                            return view! { <div></div> }.into_any();
                        }
                        let text = shown_query.get();
                        if text.is_empty() {
                            return view! {
                                <>
                                    {recent.get().into_iter().map(|target| {
                                        let result = SearchResult {
                                            name: target.name.clone(),
                                            lng: target.lng.parse().unwrap_or(0.0),
                                            lat: target.lat.parse().unwrap_or(0.0),
                                        };
                                        let click = click_result.clone();
                                        view! {
                                            <button type="button" class="search-result"
                                                on:click=move |_| (click)(result.clone())>
                                                <div class="circle"></div>
                                                <div class="name">{target.name}</div>
                                                <hr />
                                            </button>
                                        }
                                    }).collect_view()}
                                </>
                            }.into_any();
                        }
                        let list = results.get();
                        let query_text = text.clone();
                        view! {
                            <div style="font-size: 1rem;">
                                "recherche de "<span style="font-weight: 700;">{query_text}</span>
                            </div>
                            {list.into_iter().enumerate().map(|(index, result)| {
                                let click = click_result.clone();
                                let result_clone = result.clone();
                                let selected_now = selected.get() == index as i32;
                                view! {
                                    <button type="button" class=if selected_now { "search-result selected" } else { "search-result" }
                                        on:click=move |_| (click)(result_clone.clone())>
                                        <div class="circle"></div>
                                        <div class="name">{result.name}</div>
                                        <hr />
                                    </button>
                                }
                            }).collect_view()}
                        }.into_any()
                    }}
                </div>
            </div>
        </div>
    }
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(*byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
struct FediverseMe {
    connected: bool,
    acct: String,
    profile_url: String,
    error: Option<String>,
}

#[component]
pub fn Menu() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let menu_open = RwSignal::new(false);
    let fediverse_open = RwSignal::new(false);
    let fediverse = RwSignal::new(FediverseMe::default());
    let toast = RwSignal::new(Option::<String>::None);
    let install_app_visible = RwSignal::new(false);
    let ios_visible = RwSignal::new(false);
    let android_visible = RwSignal::new(false);
    let rv_active = dom::search_param("rv").as_deref() == Some("1");

    let refresh_fediverse = {
        let fediverse = fediverse;
        move || {
            spawn_local(async move {
                if let Ok(value) = crate::api::get_value("/fediverse/me").await {
                    if value.get("connected").and_then(|v| v.as_bool()) == Some(true) {
                        let account = value.get("account").cloned().unwrap_or(serde_json::json!({}));
                        fediverse.set(FediverseMe {
                            connected: true,
                            acct: account.get("acct").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            profile_url: account
                                .get("profile_url")
                                .or_else(|| account.get("instance"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("/")
                                .to_string(),
                            error: None,
                        });
                    } else {
                        fediverse.set(FediverseMe::default());
                    }
                }
            });
        }
    };

    {
        let refresh = refresh_fediverse.clone();
        Effect::new(move |_| refresh());
    }
    {
        let params = dom::search_params();
        if let Some(status) = params.get("fediverse") {
            let refresh = refresh_fediverse.clone();
            let fediverse = fediverse;
            let fediverse_open = fediverse_open;
            spawn_local(async move {
                refresh();
                if status == "error" {
                    let mut value = fediverse.get_untracked();
                    value.error = Some("La connexion a échoué. Vérifiez le domaine de votre instance et réessayez.".into());
                    fediverse.set(value);
                }
                fediverse_open.set(true);
            });
            let href = dom::window().location().href().unwrap_or_default();
            if let Ok(parsed) = web_sys::Url::new(&href) {
                let params = parsed.search_params();
                params.delete("fediverse");
                parsed.set_search(&params.to_string().as_string().unwrap_or_default());
                dom::replace_state(&parsed.href());
            }
        }
    }

    // Visibilité des options d'installation.
    {
        let install_app_visible = install_app_visible;
        let ios_visible = ios_visible;
        let android_visible = android_visible;
        Effect::new(move |_| {
            install_app_visible.set(false);
            ios_visible.set(false);
            android_visible.set(false);
            if dom::is_standalone() {
                return;
            }
            if dom::has_native_install_prompt() {
                install_app_visible.set(true);
                state.menu_install_prompt_available.set(true);
            } else {
                let platform = dom::detect_platform();
                match platform.os {
                    PlatformOs::Ios => ios_visible.set(true),
                    PlatformOs::Android => android_visible.set(true),
                    _ => {}
                }
            }
        });
    }

    let state_share = state.clone();
    let feed_refresh_click = refresh_fediverse.clone();
    let state_native_install = state.clone();
    let state_osm = state.clone();
    let state_rv = state.clone();
    let state_disconnect = state.clone();

    view! {
        <div id="vi-menu-root" style="position: absolute; top: calc(0.25em + env(safe-area-inset-top, 0px)); left: calc(0.25em + env(safe-area-inset-left, 0px)); z-index: 20;">
            <button type="button" class="vi-menu-button" aria-label="Open menu"
                on:click=move |_| menu_open.update(|v| *v = !*v)>
                <span class="material-icons">{move || if menu_open.get() { "close" } else { "menu" }}</span>
            </button>
            {move || menu_open.get().then(|| view! {
                <div class="vi-menu-dropdown">
                    <button type="button" class="vi-menu-item"
                        on:click=move |_| {
                            menu_open.set(false);
                            feed_refresh_click();
                            fediverse_open.set(true);
                        }>
                        <span class="material-icons" style="font-size: 1.5rem; margin-right: 0.5em;">"account_circle"</span>
                        <div>
                            {move || if fediverse.get().connected {
                                format!("Fédivers : @{}", fediverse.get().acct)
                            } else {
                                "Se connecter avec le Fédivers".into()
                            }}
                        </div>
                    </button>
                    {move || install_app_visible.get().then(|| view! {
                        <button type="button" class="vi-menu-item"
                            on:click=move |_| {
                                menu_open.set(false);
                                let state = state_native_install.clone();
                                spawn_local(async move {
                                    let win = dom::window();
                                    let prompt = js_sys::Reflect::get(&win, &JsValue::from_str("__viInstallPrompt"))
                                        .unwrap_or(JsValue::NULL);
                                    if prompt.is_null() || prompt.is_undefined() {
                                        return;
                                    }
                                    let _ = js_sys::Reflect::set(&win, &JsValue::from_str("__viInstallPrompt"), &JsValue::NULL);
                                    dom::set_install_prompt_active(true);
                                    if let Ok(prompt_fn) = get(&prompt, "prompt").dyn_into::<js_sys::Function>() {
                                        let _ = prompt_fn.call0(&prompt);
                                    }
                                    let choice = get(&prompt, "userChoice");
                                    if let Ok(promise) = choice.dyn_into::<js_sys::Promise>() {
                                        if let Ok(result) = wasm_bindgen_futures::JsFuture::from(promise).await {
                                            let outcome = get(&result, "outcome").as_string().unwrap_or_default();
                                            if outcome != "accepted" {
                                                state.menu_install_prompt_available.set(false);
                                            }
                                        }
                                    }
                                    dom::set_install_prompt_active(false);
                                    dom::dispatch_window_event("vi-install-prompt-used");
                                });
                            }>
                            <span class="material-icons" style="font-size: 1.5rem; margin-right: 0.5em;">"install_mobile"</span>
                            <div style="font-size: 1.125rem;">"Ajouter l'application"</div>
                        </button>
                    })}
                    {move || ios_visible.get().then(|| view! {
                        <button type="button" class="vi-menu-item"
                            on:click=move |_| { menu_open.set(false); state.install_dialog.set(Some("ios")); }>
                            <img src="/pub/install/apple.png" alt="" />
                            <div style="font-size: 1.125rem;">"Installer sur iOS"</div>
                        </button>
                    })}
                    {move || android_visible.get().then(|| view! {
                        <button type="button" class="vi-menu-item"
                            on:click=move |_| { menu_open.set(false); state.install_dialog.set(Some("android")); }>
                            <img src="/pub/install/android.png" alt="" />
                            <div style="font-size: 1.125rem;">"Installer sur Android"</div>
                        </button>
                    })}
                    <a class="vi-menu-item" href="https://fedivers.veloinfo.quebec/users/nouveautes" target="_blank">
                        <img src="/pub/logo-big.png" alt="" />
                        <div style="font-size: 1.125rem;">"Infos et nouvelles"</div>
                    </a>
                    <button type="button" class="vi-menu-item"
                        on:click=move |_| {
                            menu_open.set(false);
                            if let Some(map) = state_osm.map() {
                                let zoom = map.get_zoom();
                                let center = map.get_center();
                                let url = format!("https://www.openstreetmap.org/#map={zoom}/{}/{}&layers=C", center.lat, center.lng);
                                let _ = dom::window().open_with_url(&url);
                            }
                        }>
                        <img src="/pub/osm.svg" alt="" />
                        <div style="font-size: 1.125rem;">"Editer sur OpenStreetMap"</div>
                    </button>
                    <button type="button" class="vi-menu-item"
                        on:click=move |_| {
                            let href = dom::window().location().href().unwrap_or_default();
                            if let Ok(url) = web_sys::Url::new(&href) {
                                let params = url.search_params();
                                if params.get("rv").as_deref() == Some("1") {
                                    params.delete("rv");
                                } else {
                                    let _ = params.set("rv", "1");
                                }
                                url.set_search(&params.to_string().as_string().unwrap_or_default());
                                let _ = dom::window().location().set_href(&url.href());
                            }
                            let _ = state_rv;
                        }>
                        <span class="material-icons" style="font-size: 1.5rem; margin-right: 0.5em;">"eco"</span>
                        <div style="font-size: 1.125rem; flex: 1;">"Route verte"</div>
                        {rv_active.then(|| view! { <span class="material-icons" style="font-size: 1.25rem; color: #16a34a;">"check"</span> })}
                    </button>
                    <button type="button" class="vi-menu-item"
                        on:click=move |_| {
                            menu_open.set(false);
                            let url = build_share_url(&state_share);
                            if let Some(nav) = js_sys::Reflect::get(&dom::window(), &JsValue::from_str("navigator")).ok() {
                                if let Ok(share) = get(&nav, "share").dyn_into::<js_sys::Function>() {
                                    let data = js_obj(&[
                                        ("title", JsValue::from_str("Vélo info")),
                                        ("text", JsValue::from_str("La carte cyclable")),
                                        ("url", JsValue::from_str(&url)),
                                    ]);
                                    let _ = share.call1(&nav, &data);
                                    return;
                                }
                            }
                            let toast = toast;
                            spawn_local(async move {
                                let copied = dom::copy_text(&url).await;
                                toast.set(Some(if copied { "Lien copié".into() } else { "Copie impossible".into() }));
                                dom::set_timeout(2200, move || toast.set(None));
                            });
                        }>
                        <span class="material-icons" style="font-size: 1.5rem; margin-right: 0.5em;">"share"</span>
                        <div style="font-size: 1.125rem;">"Partager la carte"</div>
                    </button>
                    <a class="vi-menu-item" href="/documentation">
                        <span class="material-icons" style="font-size: 1.5rem; margin-right: 0.5em;">"menu_book"</span>
                        <div style="font-size: 1.125rem;">"Documentation"</div>
                    </a>
                    <a href="https://openstreetmap.org/copyright" target="_blank">
                        <div style="font-size: 0.75em; color: var(--vi-text-muted, gray); margin-top: 0.5em;">
                            "Les données cartographiques sont fournies par OpenStreetMap"
                        </div>
                    </a>
                </div>
            })}
            {move || toast.get().map(|message| view! {
                <div id="menu-toast" role="status" style="position: fixed; left: 50%; bottom: calc(4.5rem + env(safe-area-inset-bottom, 0px)); transform: translateX(-50%); z-index: 60; padding: 0.5rem 0.875rem; border-radius: 999px; background-color: rgb(17 24 39 / 0.92); color: #fff; font-size: 0.85rem; pointer-events: none; white-space: nowrap;">
                    {message}
                </div>
            })}
            {move || fediverse_open.get().then(|| {
                let me = fediverse.get();
                let state_disconnect = state_disconnect.clone();
                view! {
                    <div class="vi-dialog-overlay">
                        <div class="vi-dialog" style="max-width: 32rem; background: var(--vi-surface, white);">
                            <div style="font-weight: bold; margin-bottom: 0.5rem;">"Mon compte Fédivers"</div>
                            {me.error.clone().map(|error| view! {
                                <p style="color: var(--vi-danger, #b91c1c); margin: 0 0 1rem;">{error}</p>
                            })}
                            {if me.connected {
                                view! {
                                    <>
                                        <p>
                                            "Vos nouveaux signalements sont publiés automatiquement sur "
                                            <a href=me.profile_url target="_blank" rel="noopener noreferrer" style="color: var(--vi-link, #1a73e8);">{format!("@{}", me.acct)}</a>
                                            "."
                                        </p>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                                            "Les commentaires et réponses restent fédérés par le compte Vélo info."
                                        </p>
                                        <button type="button" class="vi-outlined-button"
                                            on:click=move |_| {
                                                let state = state_disconnect.clone();
                                                spawn_local(async move {
                                                    let _ = crate::api::post_empty("/fediverse/disconnect").await;
                                                    let _ = dom::window().location().set_href("/?fediverse=disconnected");
                                                    let _ = state;
                                                });
                                            }>"Se déconnecter"</button>
                                    </>
                                }.into_any()
                            } else {
                                view! {
                                    <>
                                        <p>"Connectez votre compte Mastodon, GoToSocial, Pleroma ou Akkoma. Vos signalements seront publiés sur votre compte."</p>
                                        <form method="post" action="/fediverse/connect" style="display: flex; flex-direction: column; gap: 0.75rem; margin: 1rem 0;">
                                            <input type="text" name="instance" placeholder="mastodon.social, masto.bike…" required style="padding: 0.5rem; border: 1px solid var(--vi-border, #d1d5db); border-radius: 0.375rem;" />
                                            <button type="submit" class="vi-primary-button">"Continuer vers mon instance"</button>
                                        </form>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                                            "Vélo info ne reçoit jamais votre mot de passe : vous autorisez l'application directement sur votre instance."
                                        </p>
                                    </>
                                }.into_any()
                            }}
                            <div style="display: flex; justify-content: flex-end; margin-top: 1rem;">
                                <button type="button" class="vi-outlined-button" on:click=move |_| fediverse_open.set(false)>"Fermer"</button>
                            </div>
                        </div>
                    </div>
                }
            })}
            {state.install_dialog.get().map(|platform| view! { <InstallDialog platform=platform /> })}
        </div>
    }
}

fn build_share_url(state: &AppState) -> String {
    let href = dom::window().location().href().unwrap_or_default();
    if let Ok(url) = web_sys::Url::new(&href) {
        if let Some(map) = state.map() {
            let center = map.get_center();
            let params = url.search_params();
            let _ = params.set("lat", &format!("{:.5}", center.lat));
            let _ = params.set("lng", &format!("{:.5}", center.lng));
            let _ = params.set("zoom", &format!("{:.2}", map.get_zoom()));
            url.set_search(&params.to_string().as_string().unwrap_or_default());
        }
        url.href()
    } else {
        href
    }
}

#[component]
fn InstallDialog(platform: &'static str) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let platform_info = dom::detect_platform();
    let copy_url = {
        move || {
            spawn_local(async move {
                let _ = dom::copy_text(&dom::current_url()).await;
            });
        }
    };
    view! {
        <div class="vi-dialog-overlay">
            <div class="vi-dialog" style="max-width: 400px; background: var(--vi-surface, white);">
                {if platform == "ios" {
                    let other = platform_info.in_app || (platform_info.os == PlatformOs::Ios && !platform_info.is_safari);
                    let message = if platform_info.in_app {
                        "Vous êtes dans un navigateur intégré à une application (Facebook, Instagram, etc.), qui ne permet pas d'installer l'application.".to_string()
                    } else {
                        "Pour installer l'application sur votre iPhone ou iPad, ouvrez ce site dans Safari.".to_string()
                    };
                    view! {
                        <>
                            <div style="font-weight: bold; margin-bottom: 0.5rem;">"Installer Véloinfo sur iOS"</div>
                            {if other {
                                view! {
                                    <>
                                        <p>{message}</p>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">"Copiez le lien et ouvrez-le dans Safari pour installer l'application."</p>
                                        <button type="button" class="vi-outlined-button" on:click=move |_| copy_url()>"Copier le lien"</button>
                                    </>
                                }.into_any()
                            } else {
                                view! {
                                    <>
                                        <p>"1. Touchez le bouton "<strong>"Partager"</strong>" dans la barre Safari."</p>
                                        <img src="/pub/install/ios-share.jpg" alt="Bouton Partager de Safari" style="max-width: 100%; width: 12em; margin: 0.75em 0 1em;" />
                                        <p>"2. Faites défiler le menu et touchez "<strong>"Ajouter à l'écran d'accueil"</strong>"."</p>
                                        <p>"3. Touchez "<strong>"Ajouter"</strong>"."</p>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">"L'installation doit être faite depuis Safari. Une fois installée, Véloinfo s'ouvre en plein écran et peut être utilisée hors ligne."</p>
                                    </>
                                }.into_any()
                            }}
                        </>
                    }.into_any()
                } else {
                    view! {
                        <>
                            <div style="font-weight: bold; margin-bottom: 0.5rem;">"Installer Véloinfo sur Android"</div>
                            {if platform_info.in_app {
                                view! {
                                    <>
                                        <p>"Vous êtes dans un navigateur intégré à une application, qui ne permet pas d'installer Véloinfo."</p>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">"Copiez le lien et ouvrez-le dans Chrome pour installer l'application."</p>
                                        <button type="button" class="vi-outlined-button" on:click=move |_| copy_url()>"Copier le lien"</button>
                                    </>
                                }.into_any()
                            } else {
                                view! {
                                    <>
                                        <p>"1. Touchez le menu "<strong>"⋮"</strong>" de votre navigateur."</p>
                                        <p>"2. Touchez "<strong>"Installer l'application"</strong>" ou "<strong>"Ajouter à l'écran d'accueil"</strong>"."</p>
                                        <p>"3. Confirmez l'installation."</p>
                                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">"Si l'option n'apparaît pas, ouvrez veloinfo.quebec dans Chrome."</p>
                                    </>
                                }.into_any()
                            }}
                        </>
                    }.into_any()
                }}
                <div style="display: flex; justify-content: flex-end; margin-top: 1rem;">
                    <button type="button" class="vi-outlined-button" on:click=move |_| state.install_dialog.set(None)>"Fermer"</button>
                </div>
            </div>
        </div>
    }
}

#[component]
pub fn InstallBanner() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let mode = RwSignal::new(None::<&'static str>);

    {
        let state = state.clone();
        Effect::new(move |_| {
            let dismissed = dom::session_storage()
                .and_then(|s| s.get_item("vi-install-banner-dismissed").ok().flatten())
                .as_deref()
                == Some("1");
            if dom::is_standalone() || dismissed {
                mode.set(None);
                return;
            }
            if dom::has_native_install_prompt() {
                mode.set(Some("native"));
            } else {
                let platform = dom::detect_platform();
                if platform.os == PlatformOs::Ios && platform.is_safari {
                    mode.set(Some("ios"));
                }
            }
            // Les événements d'installation peuvent arriver après le chargement.
            let win = dom::window();
            let mode_evt = mode;
            let listener = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                if !dom::is_standalone() && dom::has_native_install_prompt() {
                    mode_evt.set(Some("native"));
                }
            });
            let _ = win.add_event_listener_with_callback("vi-install-prompt-available", listener.as_ref().unchecked_ref());
            listener.forget();
            let mode_installed = mode;
            let installed = Closure::<dyn FnMut(JsValue)>::new(move |_| mode_installed.set(None));
            let _ = win.add_event_listener_with_callback("vi-app-installed", installed.as_ref().unchecked_ref());
            installed.forget();
            dom::set_timeout(2000, move || {
                if mode.get_untracked().is_none() && dom::has_native_install_prompt() {
                    mode.set(Some("native"));
                }
            });
            let _ = state;
        });
    }

    let state_activate = state.clone();
    view! {
        {move || mode.get().map(|current| {
            let state = state_activate.clone();
            let is_native = current == "native";
            view! {
                <div style="position: fixed; left: calc(0.75rem + env(safe-area-inset-left, 0px)); right: calc(0.75rem + env(safe-area-inset-right, 0px)); bottom: calc(0.75rem + env(safe-area-inset-bottom, 0px)); z-index: 40; display: flex; justify-content: center; pointer-events: none;">
                    <div class="vi-install-banner" style="pointer-events: auto; display: flex; align-items: center; gap: 0.75rem; width: 100%; max-width: 30rem; padding: 0.875rem 1rem; border-radius: 0.75rem; background-color: var(--vi-surface, #fff); color: var(--vi-text, #1f2937); border: 1px solid var(--vi-border, rgb(209 213 219)); box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);">
                        <div style="display: flex; align-items: center; justify-content: center; width: 2.75rem; height: 2.75rem; flex-shrink: 0; border-radius: 0.5rem; overflow: hidden;">
                            <img src="/pub/icon-192.png" alt="" style="width: 100%; height: 100%; object-fit: cover;" />
                        </div>
                        <div style="flex: 1; min-width: 0;">
                            <div style="font-weight: 600; font-size: 0.95rem; line-height: 1.25;">"Installer Véloinfo"</div>
                            <div style="font-size: 0.8rem; color: var(--vi-text-muted, #6b7280); line-height: 1.3; margin-top: 0.15rem;">
                                {if is_native {
                                    "Ajoutez l'application à votre écran d'accueil pour y accéder rapidement."
                                } else {
                                    "Ajoutez Véloinfo à l'écran d'accueil pour l'ouvrir en plein écran."
                                }}
                            </div>
                        </div>
                        <div style="display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0;">
                            <button type="button" class="vi-primary-button"
                                on:click=move |_| {
                                    let state = state.clone();
                                    if is_native {
                                        spawn_local(async move {
                                            let win = dom::window();
                                            let prompt = js_sys::Reflect::get(&win, &JsValue::from_str("__viInstallPrompt")).unwrap_or(JsValue::NULL);
                                            if !prompt.is_null() && !prompt.is_undefined() {
                                                let _ = js_sys::Reflect::set(&win, &JsValue::from_str("__viInstallPrompt"), &JsValue::NULL);
                                                dom::set_install_prompt_active(true);
                                                if let Ok(f) = get(&prompt, "prompt").dyn_into::<js_sys::Function>() {
                                                    let _ = f.call0(&prompt);
                                                }
                                                let choice = get(&prompt, "userChoice");
                                                let mut accepted = false;
                                                if let Ok(promise) = choice.dyn_into::<js_sys::Promise>() {
                                                    if let Ok(result) = wasm_bindgen_futures::JsFuture::from(promise).await {
                                                        accepted = get(&result, "outcome").as_string().as_deref() == Some("accepted");
                                                    }
                                                }
                                                dom::set_install_prompt_active(false);
                                                dom::dispatch_window_event("vi-install-prompt-used");
                                                if accepted {
                                                    mode.set(None);
                                                }
                                            }
                                            let _ = state;
                                        });
                                    } else {
                                        state.install_dialog.set(Some("ios"));
                                    }
                                }>
                                {if is_native { "Ajouter l'application" } else { "Comment faire ?" }}
                            </button>
                            <button type="button" style="border: none; background: transparent; color: var(--vi-text-muted, #6b7280); cursor: pointer; padding: 0.25rem;" aria-label="Fermer"
                                on:click=move |_| {
                                    if let Some(storage) = dom::session_storage() {
                                        let _ = storage.set_item("vi-install-banner-dismissed", "1");
                                    }
                                    mode.set(None);
                                }>
                                <span class="material-icons" style="font-size: 1.25rem;">"close"</span>
                            </button>
                        </div>
                    </div>
                </div>
            }
        })}
    }
}

#[component]
pub fn Onboarding() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    {
        let state = state.clone();
        Effect::new(move |_| {
            if state.show_onboarding.get_untracked() {
                return;
            }
            let coarse = js_sys::Reflect::get(&dom::window(), &JsValue::from_str("matchMedia"))
                .ok()
                .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
                .and_then(|f| f.call1(&dom::window(), &JsValue::from_str("(max-width: 768px), (pointer: coarse)")).ok())
                .and_then(|mql| get(&mql, "matches").as_bool())
                .unwrap_or(false);
            if !coarse {
                return;
            }
            let local = dom::local_storage();
            if dom::storage_get(&local, "vi-map-onboarding-seen").as_deref() == Some("1") {
                return;
            }
            let params = dom::search_params();
            if params.has("start_lng") || params.has("point_lng") || params.has("report") {
                return;
            }
            state.show_onboarding.set(true);
            let state_dismiss = state.clone();
            let dismiss = move || {
                let local = dom::local_storage();
                dom::storage_set(&local, "vi-map-onboarding-seen", "1");
                state_dismiss.show_onboarding.set(false);
            };
            let keydown = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| {
                if ev.key() == "Escape" {
                    dismiss();
                }
            });
            let _ = dom::window().add_event_listener_with_callback("keydown", keydown.as_ref().unchecked_ref());
            keydown.forget();
            if let Some(map) = state.map() {
                let state_drag = state.clone();
                map.once("dragstart", move |_| {
                    let local = dom::local_storage();
                    dom::storage_set(&local, "vi-map-onboarding-seen", "1");
                    state_drag.show_onboarding.set(false);
                });
                let state_click = state.clone();
                map.once("click", move |_| {
                    let local = dom::local_storage();
                    dom::storage_set(&local, "vi-map-onboarding-seen", "1");
                    state_click.show_onboarding.set(false);
                });
            }
        });
    }
    let state_locate = state.clone();
    let state_dismiss = state.clone();
    view! {
        {move || state.show_onboarding.get().then(|| view! {
            <div style="position: fixed; top: calc(3.6rem + env(safe-area-inset-top, 0px)); left: calc(0.75rem + env(safe-area-inset-left, 0px)); right: calc(3.75rem + env(safe-area-inset-right, 0px)); z-index: 35; max-width: 26rem; margin: 0 auto; pointer-events: none;">
                <div style="pointer-events: auto; display: flex; flex-direction: column; gap: 0.5rem; padding: 0.75rem 0.875rem; border-radius: 0.75rem; background-color: var(--vi-surface, #fff); color: var(--vi-text, #1f2937); border: 1px solid var(--vi-border, rgb(209 213 219)); box-shadow: 0 8px 24px rgb(0 0 0 / 0.18); font-size: 0.82rem; line-height: 1.3;">
                    <div style="display: flex; align-items: flex-start; gap: 0.5rem;">
                        <span class="material-icons" style="flex-shrink: 0; margin-top: 0.05rem; font-size: 1.25rem; color: var(--vi-link, #1a73e8);">"pan_tool"</span>
                        <div>
                            <div style="font-weight: 600; font-size: 0.9rem;">"Explorer la carte"</div>
                            <div style="color: var(--vi-text-muted, #6b7280);">
                                "Glissez et pincez pour zoomer, puis touchez un point pour voir les pistes et calculer un itinéraire."
                            </div>
                        </div>
                    </div>
                    <div style="display: flex; align-items: center; justify-content: flex-end; gap: 0.25rem;">
                        <button type="button" class="vi-primary-button" style="border-radius: 999px; padding: 0.4rem 0.8rem; font-size: 0.8rem;"
                            on:click=move |_| {
                                if let Some(map) = state_locate.map() {
                                    dom::trigger_geolocate_control(&map.geolocate);
                                }
                                let local = dom::local_storage();
                                dom::storage_set(&local, "vi-map-onboarding-seen", "1");
                                state_locate.show_onboarding.set(false);
                            }>"Me localiser"</button>
                        <button type="button" style="border: none; background: transparent; color: var(--vi-text-muted, #6b7280); cursor: pointer; padding: 0.2rem; border-radius: 999px;" aria-label="Fermer l'aide"
                            on:click=move |_| {
                                let local = dom::local_storage();
                                dom::storage_set(&local, "vi-map-onboarding-seen", "1");
                                state_dismiss.show_onboarding.set(false);
                            }>
                            <span class="material-icons" style="font-size: 1.25rem;">"close"</span>
                        </button>
                    </div>
                </div>
            </div>
        })}
    }
}

#[component]
pub fn MobilizonEvents() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let started = Local::new(std::cell::Cell::new(false));
    Effect::new(move |_| {
        if started.get() {
            return;
        }
        started.set(true);
        let state = state.clone();
        spawn_local(async move {
            let now = js_sys::Date::new_0();
            let later = js_sys::Date::new_0();
            later.set_date(now.get_date() as u32 + 28);
            let query = r#"query SearchEvents($beginsOn: DateTime, $endsOn: DateTime) {
                searchEvents(beginsOn: $beginsOn, endsOn: $endsOn, tags: "vélo") {
                    total elements { id title uuid beginsOn endsOn picture { url } physicalAddress { street locality geom } }
                }
            }"#;
            let variables = serde_json::json!({
                "beginsOn": now.to_iso_string().as_string().unwrap_or_default(),
                "endsOn": later.to_iso_string().as_string().unwrap_or_default(),
            });
            let payload = serde_json::json!({"query": query, "variables": variables});
            let Ok(result) = crate::api::post_json_value("https://evenement.facil.services/api", &payload).await else {
                return;
            };
            let Some(events) = result
                .get("data")
                .and_then(|d| d.get("searchEvents"))
                .and_then(|s| s.get("elements"))
                .and_then(|e| e.as_array())
            else {
                return;
            };
            let Some(map) = state.map() else { return };
            for event in events {
                let Some(address) = event.get("physicalAddress") else { continue };
                let Some(geom) = address.get("geom").and_then(|g| g.as_str()) else { continue };
                let coords: Vec<f64> = geom.split(';').filter_map(|v| v.trim().parse().ok()).collect();
                if coords.len() < 2 {
                    continue;
                }
                let pos = LngLat::new(coords[0], coords[1]);
                let uuid = event.get("uuid").and_then(|v| v.as_str()).unwrap_or("");
                let title = event.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let begins_on = event.get("beginsOn").and_then(|v| v.as_str()).unwrap_or("");
                let begins_date = js_sys::Date::new(&JsValue::from_str(begins_on));
                let day = begins_date.get_date() as u32;
                let hour = begins_date.get_hours();
                let month_names = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
                let month = month_names.get(begins_date.get_month() as usize).copied().unwrap_or("");
                let date_str = format!("{} {month} à {hour}h", begins_date.get_date());
                let street = address.get("street").and_then(|v| v.as_str()).unwrap_or("");
                let locality = address.get("locality").and_then(|v| v.as_str()).unwrap_or("");
                let picture = event
                    .get("picture")
                    .and_then(|p| p.get("url"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("");
                let popup_html = format!(
                    r#"<div><h3><a href="https://evenement.facil.services/events/{uuid}">{title}</a></h3><p><strong>Quand:</strong> {date_str}</p><p><strong>Où:</strong> {street}, {locality}</p>{picture_html}<div style="display: flex; justify-content: center; margin-top: 8px;"><button id="route_md-filled-button" class="vi-primary-button"><img src="/pub/directions.png" style="width: 1rem; height: 1rem; margin-right: 0.25rem;" />itinéraire</button></div></div>"#,
                    picture_html = if picture.is_empty() { String::new() } else { format!(r#"<img src="{picture}" alt="{title}" style="width:100%;height:auto;"/>"#) }
                );
                let doc = dom::document();
                let Ok(element) = doc.create_element("div") else { continue };
                element.set_inner_html(&format!(
                    r##"<svg width="42" height="42" viewBox="0 0 42 42" fill="none"><rect x="5.25" y="10.5" width="31.5" height="26.25" rx="5.25" fill="#fff" stroke="#1976d2" stroke-width="2.625"/><rect x="5.25" y="10.5" width="31.5" height="5.25" fill="#1976d2"/><rect x="13.125" y="2.625" width="5.25" height="10.5" rx="2.625" fill="#1976d2"/><rect x="23.625" y="2.625" width="5.25" height="10.5" rx="2.625" fill="#1976d2"/><text x="21" y="28.875" text-anchor="middle" alignment-baseline="middle" fill="#1976d2" font-size="15.75" font-family="Arial">{day}</text></svg>"##
                ));
                let _ = element.set_attribute("style", "width:32px;height:32px;");
                let marker = map.create_marker_with_element(element.into(), pos);
                let popup_options = js_obj(&[("offset", JsValue::from_f64(25.0))]);
                let popup = match map::construct("Popup", &js_sys::Array::of1(&popup_options)) {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                call(&popup, "setHTML", &[JsValue::from_str(&popup_html)]);
                call(&marker, "setPopup", &[popup.clone()]);
                map.add_marker_to_map(&marker);
                let map_clone = map.clone();
                let state_click = state.clone();
                let marker_for_popup = marker.clone();
                let marker_for_click = marker.clone();
                let popup_open = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                    if let Ok(content) = get(&marker_for_popup, "getPopup")
                        .dyn_into::<js_sys::Function>()
                        .and_then(|f| f.call0(&marker_for_popup).map_err(|_| JsValue::NULL))
                    {
                        let el = call(&content, "getElement", &[]);
                        let btn = call(&el, "querySelector", &[JsValue::from_str("#route_md-filled-button")]);
                        if !btn.is_null() && !btn.is_undefined() {
                            let state_route = state_click.clone();
                            let map_route = map_clone.clone();
                            let marker_route = marker_for_popup.clone();
                            let listener = Closure::<dyn FnMut(JsValue)>::new(move |_| {
                                state_route.remove_end_marker();
                                state_route.remove_start_marker();
                                state_route.set_end_marker(Some(pos));
                                call(&marker_route, "togglePopup", &[]);
                                let _ = map_route;
                                state_route.start_route(false);
                            });
                            let _ = call(&btn, "addEventListener", &[JsValue::from_str("click"), listener.into_js_value()]);
                        }
                    }
                });
                call(&popup, "on", &[JsValue::from_str("open"), popup_open.into_js_value()]);
                let marker_click = marker_for_click.clone();
                let toggle = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
                    call(&marker_click, "togglePopup", &[]);
                    if let Ok(stop) = get(&ev, "stopPropagation").dyn_into::<js_sys::Function>() {
                        let _ = stop.call0(&ev);
                    }
                });
                let el_js: JsValue = call(&marker, "getElement", &[]).into();
                let _ = call(&el_js, "addEventListener", &[JsValue::from_str("click"), toggle.into_js_value()]);
            }
        });
    });
    view! { <div></div> }
}
