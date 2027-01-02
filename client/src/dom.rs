#![allow(dead_code)]
use crate::geo::LngLat;
use js_sys::{Function, Promise, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

pub fn document() -> web_sys::Document {
    window().document().expect("document")
}

pub fn reflect_get(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

pub fn reflect_call1(obj: &JsValue, method: &str, arg: &JsValue) -> Result<JsValue, JsValue> {
    let func: Function = Reflect::get(obj, &JsValue::from_str(method))?.unchecked_into();
    func.apply(obj, &js_sys::Array::of1(arg))
}

pub fn reflect_call2(obj: &JsValue, method: &str, a: &JsValue, b: &JsValue) -> Result<JsValue, JsValue> {
    let func: Function = Reflect::get(obj, &JsValue::from_str(method))?.unchecked_into();
    func.apply(obj, &js_sys::Array::of2(a, b))
}

pub fn local_storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

pub fn session_storage() -> Option<web_sys::Storage> {
    window().session_storage().ok().flatten()
}

pub fn storage_get(storage: &Option<web_sys::Storage>, key: &str) -> Option<String> {
    storage.as_ref()?.get_item(key).ok().flatten()
}

pub fn storage_set(storage: &Option<web_sys::Storage>, key: &str, value: &str) {
    if let Some(storage) = storage {
        let _ = storage.set_item(key, value);
    }
}

pub fn storage_remove(storage: &Option<web_sys::Storage>, key: &str) {
    if let Some(storage) = storage {
        let _ = storage.remove_item(key);
    }
}

pub fn get_cookie(name: &str) -> Option<String> {
    let cookie = js_sys::Reflect::get(&document(), &JsValue::from_str("cookie"))
        .ok()?
        .as_string()?;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some((key, value)) = part.split_once('=') {
            if key == name {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub fn set_cookie(name: &str, value: &str, max_age: u32) {
    let _ = js_sys::Reflect::set(
        &document(),
        &JsValue::from_str("cookie"),
        &JsValue::from_str(&format!(
            "{name}={value};max-age={max_age};path=/;samesite=strict"
        )),
    );
}

pub fn search_params() -> web_sys::UrlSearchParams {
    web_sys::UrlSearchParams::new_with_str(&window().location().search().unwrap_or_default())
        .unwrap_or_else(|_| web_sys::UrlSearchParams::new().unwrap())
}

pub fn search_param(name: &str) -> Option<String> {
    search_params().get(name)
}

pub fn current_url() -> String {
    window().location().href().unwrap_or_default()
}

pub fn pathname() -> String {
    window().location().pathname().unwrap_or_default()
}

pub fn replace_state(url: &str) {
    let win = window();
    let active = Reflect::get(&win, &JsValue::from_str("__viInstallPromptActive"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if active {
        let deferred = Reflect::get(&win, &JsValue::from_str("__viDeferredReplaceStates"))
            .unwrap_or(JsValue::UNDEFINED);
        let arr = if deferred.is_array() {
            deferred
        } else {
            let array = js_sys::Array::new();
            let _ = Reflect::set(&win, &JsValue::from_str("__viDeferredReplaceStates"), &array);
            array.into()
        };
        if let Ok(array) = arr.dyn_into::<js_sys::Array>() {
            array.push(&JsValue::from_str(url));
        }
        return;
    }
    let _ = window()
        .history()
        .and_then(|h| h.replace_state_with_url(&JsValue::NULL, "", Some(url)));
}

pub fn set_install_prompt_active(active: bool) {
    let win = window();
    let _ = Reflect::set(
        &win,
        &JsValue::from_str("__viInstallPromptActive"),
        &JsValue::from_bool(active),
    );
    if !active {
        let deferred = Reflect::get(&win, &JsValue::from_str("__viDeferredReplaceStates"))
            .unwrap_or(JsValue::UNDEFINED);
        if let Ok(array) = deferred.dyn_into::<js_sys::Array>() {
            if array.length() > 0 {
                let urls: Vec<JsValue> = array.iter().collect();
                for url in urls {
                    if let Some(url) = url.as_string() {
                        let _ = window()
                            .history()
                            .and_then(|h| h.replace_state_with_url(&JsValue::NULL, "", Some(&url)));
                    }
                }
                array.set_length(0);
            }
        }
    }
}

pub fn has_native_install_prompt() -> bool {
    let win = window();
    let prompt = Reflect::get(&win, &JsValue::from_str("__viInstallPrompt")).unwrap_or(JsValue::NULL);
    !prompt.is_null() && !prompt.is_undefined() && !is_standalone()
}

pub fn is_standalone() -> bool {
    let win = window();
    let media = ["(display-mode: standalone)", "(display-mode: fullscreen)", "(display-mode: minimal-ui)"]
        .iter()
        .any(|q| {
            Reflect::get(&win, &JsValue::from_str("matchMedia"))
                .ok()
                .and_then(|f| f.dyn_into::<Function>().ok())
                .and_then(|f| f.call1(&win, &JsValue::from_str(q)).ok())
                .and_then(|mql| Reflect::get(&mql, &JsValue::from_str("matches")).ok())
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        });
    let nav = win.navigator();
    let safari_standalone = Reflect::get(&nav, &JsValue::from_str("standalone"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let referrer = document().referrer();
    let android_app = referrer.starts_with("android-app://");
    media || safari_standalone || android_app
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformOs {
    Ios,
    Android,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct Platform {
    pub os: PlatformOs,
    pub in_app: bool,
    pub is_safari: bool,
}

pub fn detect_platform() -> Platform {
    let win = window();
    let ua = win.navigator().user_agent().unwrap_or_default();
    let platform = win.navigator().platform().unwrap_or_default();
    let max_touch = Reflect::get(&win.navigator(), &JsValue::from_str("maxTouchPoints"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let is_pad_os = platform == "MacIntel" && max_touch > 1.0;
    let in_app_re = ["FBAN", "FBAV", "FB_IAB", "Instagram", "Messenger", "MicroMessenger", "Line/", "TikTok", "Snapchat", "LinkedInApp", "Twitter", "; wv)"];
    let ios_other_re = ["CriOS", "FxiOS", "EdgiOS", "OPiOS", "GSA/", "DuckDuckGo"];
    if ua.contains("iPad") || ua.contains("iPhone") || ua.contains("iPod") || is_pad_os {
        let in_app = in_app_re.iter().any(|needle| ua.contains(needle));
        let other_browser = ios_other_re.iter().any(|needle| ua.contains(needle));
        return Platform {
            os: PlatformOs::Ios,
            in_app,
            is_safari: !in_app && !other_browser,
        };
    }
    if ua.to_ascii_lowercase().contains("android") {
        let in_app = in_app_re.iter().any(|needle| ua.contains(needle));
        return Platform {
            os: PlatformOs::Android,
            in_app,
            is_safari: false,
        };
    }
    Platform {
        os: PlatformOs::Other,
        in_app: false,
        is_safari: false,
    }
}

pub async fn copy_text(text: &str) -> bool {
    let win = window();
    let clipboard = Reflect::get(&win.navigator(), &JsValue::from_str("clipboard")).unwrap_or(JsValue::UNDEFINED);
    if !clipboard.is_undefined() && !clipboard.is_null() {
        if let Ok(write_fn) = Reflect::get(&clipboard, &JsValue::from_str("writeText")) {
            if let Ok(func) = write_fn.dyn_into::<Function>() {
                if let Ok(promise) = func.call1(&clipboard, &JsValue::from_str(text)) {
                    if let Ok(promise) = promise.dyn_into::<Promise>() {
                        if JsFuture::from(promise).await.is_ok() {
                            return true;
                        }
                    }
                }
            }
        }
    }
    let doc = document();
    let Some(body) = doc.body() else { return false };
    let textarea = doc
        .create_element("textarea")
        .ok()
        .and_then(|e| e.dyn_into::<web_sys::HtmlTextAreaElement>().ok());
    let Some(textarea) = textarea else { return false };
    textarea.set_value(text);
    textarea.set_attribute("readonly", "").ok();
    let style = textarea.style();
    let _ = style.set_property("position", "fixed");
    let _ = style.set_property("opacity", "0");
    let _ = body.append_child(&textarea);
    textarea.select();
    let copied = Reflect::get(&doc, &JsValue::from_str("execCommand"))
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| {
            let promise = f.call1(&doc, &JsValue::from_str("copy")).ok()?;
            promise.as_bool()
        })
        .unwrap_or(false);
    let _ = textarea.remove();
    copied
}

pub fn speak(text: &str) {
    let win = window();
    let synth = Reflect::get(&win, &JsValue::from_str("speechSynthesis")).unwrap_or(JsValue::UNDEFINED);
    if synth.is_undefined() || synth.is_null() {
        return;
    }
    let Ok(utterance_ctor) = Reflect::get(&win, &JsValue::from_str("SpeechSynthesisUtterance")) else {
        return;
    };
    let ctor: Function = match utterance_ctor.dyn_into() {
        Ok(f) => f,
        Err(_) => return,
    };
    let utterance = match ctor.call1(&win, &JsValue::from_str(text)) {
        Ok(u) => u,
        Err(_) => return,
    };
    let _ = Reflect::set(&utterance, &JsValue::from_str("lang"), &JsValue::from_str("fr-FR"));
    if let Ok(speak_fn) = Reflect::get(&synth, &JsValue::from_str("speak")) {
        if let Ok(f) = speak_fn.dyn_into::<Function>() {
            let _ = f.call1(&synth, &utterance);
        }
    }
}

#[derive(Clone, Debug)]
pub struct GeoPosition {
    pub lat: f64,
    pub lng: f64,
    pub accuracy: f64,
    pub speed: Option<f64>,
}

pub async fn get_current_position(timeout_ms: Option<i32>) -> Result<GeoPosition, String> {
    let win = window();
    let geolocation = win.navigator().geolocation().map_err(|_| "Géolocalisation indisponible".to_string())?;
    let (sender, receiver) = futures::channel::oneshot::channel::<Result<GeoPosition, String>>();
    let sender = Rc::new(RefCell::new(Some(sender)));

    let success_sender = sender.clone();
    let success = Closure::<dyn FnMut(JsValue)>::new(move |position: JsValue| {
        let coords = reflect_get(&position, "coords");
        let lat = reflect_get(&coords, "latitude").as_f64().unwrap_or(f64::NAN);
        let lng = reflect_get(&coords, "longitude").as_f64().unwrap_or(f64::NAN);
        let accuracy = reflect_get(&coords, "accuracy").as_f64().unwrap_or(0.0);
        let speed = reflect_get(&coords, "speed").as_f64();
        if let Some(tx) = success_sender.borrow_mut().take() {
            let _ = tx.send(Ok(GeoPosition { lat, lng, accuracy, speed }));
        }
    });
    let error_sender = sender.clone();
    let error = Closure::<dyn FnMut(JsValue)>::new(move |err: JsValue| {
        let message = reflect_get(&err, "message")
            .as_string()
            .unwrap_or_else(|| "timeout".to_string());
        if let Some(tx) = error_sender.borrow_mut().take() {
            let _ = tx.send(Err(message));
        }
    });
    let options = web_sys::PositionOptions::new();
    options.set_enable_high_accuracy(true);
    options.set_timeout(timeout_ms.unwrap_or(10000) as u32);
    options.set_maximum_age(60000);
    if geolocation
        .get_current_position_with_error_callback_and_options(
            success.as_ref().unchecked_ref::<Function>(),
            Some(error.as_ref().unchecked_ref::<Function>()),
            &options,
        )
        .is_err()
    {
        return Err("Géolocalisation refusée".into());
    }
    let result = receiver.await.unwrap_or_else(|_| Err("Géolocalisation interrompue".into()));
    success.forget();
    error.forget();
    result
}

pub fn trigger_geolocate_control(control: &JsValue) {
    if let Ok(func) = Reflect::get(control, &JsValue::from_str("trigger")) {
        if let Ok(f) = func.dyn_into::<Function>() {
            let _ = f.call0(control);
        }
    }
}

pub fn request_wake_lock() {
    let win = window();
    let nav = win.navigator();
    let Ok(wake_lock) = Reflect::get(&nav, &JsValue::from_str("wakeLock")) else { return };
    if wake_lock.is_undefined() || wake_lock.is_null() {
        return;
    }
    if let Ok(req_fn) = Reflect::get(&wake_lock, &JsValue::from_str("request")) {
        if let Ok(f) = req_fn.dyn_into::<Function>() {
            let _ = f.call1(&wake_lock, &JsValue::from_str("screen"));
        }
    }
}

pub fn notify_usage_position(lat: f64, lng: f64, zoom: f64) {
    let win = window();
    let Ok(detail) = js_sys::Object::new().dyn_into::<JsValue>() else { return };
    let _ = Reflect::set(&detail, &JsValue::from_str("lat"), &JsValue::from_f64(lat));
    let _ = Reflect::set(&detail, &JsValue::from_str("lng"), &JsValue::from_f64(lng));
    let _ = Reflect::set(&detail, &JsValue::from_str("zoom"), &JsValue::from_f64(zoom));
    let init = js_sys::Object::new();
    let _ = Reflect::set(&init, &JsValue::from_str("detail"), &detail);
    if let Ok(ctor) = Reflect::get(&win, &JsValue::from_str("CustomEvent")) {
        if let Ok(f) = ctor.dyn_into::<Function>() {
            if let Ok(event) = f.call2(&win, &JsValue::from_str("vi-map-position"), &init) {
                if let Ok(dispatch) = Reflect::get(&win, &JsValue::from_str("dispatchEvent")) {
                    if let Ok(df) = dispatch.dyn_into::<Function>() {
                        let _ = df.call1(&win, &event);
                    }
                }
            }
        }
    }
}

pub fn dispatch_window_event(name: &str) {
    let win = window();
    if let Ok(ctor) = Reflect::get(&win, &JsValue::from_str("Event")) {
        if let Ok(f) = ctor.dyn_into::<Function>() {
            if let Ok(event) = f.call1(&win, &JsValue::from_str(name)) {
                if let Ok(dispatch) = Reflect::get(&win, &JsValue::from_str("dispatchEvent")) {
                    if let Ok(df) = dispatch.dyn_into::<Function>() {
                        let _ = df.call1(&win, &event);
                    }
                }
            }
        }
    }
}

pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

pub fn random_uuid() -> String {
    let win = window();
    let crypto = Reflect::get(&win, &JsValue::from_str("crypto")).unwrap_or(JsValue::UNDEFINED);
    if let Ok(func) = Reflect::get(&crypto, &JsValue::from_str("randomUUID")) {
        if let Ok(f) = func.dyn_into::<Function>() {
            if let Ok(value) = f.call0(&crypto) {
                if let Some(s) = value.as_string() {
                    return s;
                }
            }
        }
    }
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (js_sys::Math::random() * u32::MAX as f64) as u32,
        (js_sys::Math::random() * 0xffff as f64) as u32,
        (js_sys::Math::random() * 0x0fff as f64) as u32,
        ((js_sys::Math::random() * 0x3fff as f64) as u32) | 0x8000,
        (js_sys::Math::random() * 281_474_976_710_655.0) as u64,
    )
}

pub fn set_theme(theme: &str) {
    let _ = document()
        .document_element()
        .map(|el| el.set_attribute("data-theme", theme));
}

pub fn prefers_dark() -> bool {
    let win = window();
    Reflect::get(&win, &JsValue::from_str("matchMedia"))
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&win, &JsValue::from_str("(prefers-color-scheme: dark)")).ok())
        .and_then(|mql| Reflect::get(&mql, &JsValue::from_str("matches")).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn is_mobile_ua() -> bool {
    let ua = window().navigator().user_agent().unwrap_or_default().to_ascii_lowercase();
    ua.contains("android") || ua.contains("iphone") || ua.contains("ipad") || ua.contains("ipod")
}

pub fn is_firefox() -> bool {
    window()
        .navigator()
        .user_agent()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("firefox")
}

pub fn lng_lat_from_value(value: &JsValue) -> Option<LngLat> {
    let lng = reflect_get(value, "lng").as_f64()?;
    let lat = reflect_get(value, "lat").as_f64()?;
    Some(LngLat::new(lng, lat))
}

pub fn set_timeout(ms: i32, callback: impl FnOnce() + 'static) {
    let cb = Closure::once_into_js(callback);
    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(
        cb.unchecked_ref(),
        ms,
    );
}

pub fn set_interval(ms: i32, callback: impl FnMut() + 'static) -> i32 {
    let cb = Closure::<dyn FnMut()>::new(callback);
    let id = window()
        .set_interval_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms)
        .unwrap_or(0);
    cb.forget();
    id
}

pub fn clear_interval(id: i32) {
    let _ = window().clear_interval_with_handle(id);
}

pub fn fetch_promise_to_js(promise: Promise) -> impl std::future::Future<Output = Result<JsValue, JsValue>> {
    JsFuture::from(promise)
}

pub fn eval_js_object(pairs: &[(&str, JsValue)]) -> js_sys::Object {
    let obj = js_sys::Object::new();
    for (key, value) in pairs {
        let _ = Reflect::set(&obj, &JsValue::from_str(key), value);
    }
    obj
}
