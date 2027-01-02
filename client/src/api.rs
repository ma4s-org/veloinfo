use serde::de::DeserializeOwned;
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

async fn request(
    url: &str,
    method: &str,
    body: Option<&JsValue>,
    content_type: Option<&str>,
) -> Result<String, String> {
    let window = web_sys::window().ok_or("window indisponible")?;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    if let Some(body) = body {
        init.set_body(body);
    }
    if let Some(content_type) = content_type {
        let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
        headers
            .set("Content-Type", content_type)
            .map_err(|e| format!("{e:?}"))?;
        init.set_headers(&headers);
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let response = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let response: web_sys::Response = response.dyn_into().map_err(|e: JsValue| format!("{e:?}"))?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let text = response.text().map_err(|e| format!("{e:?}"))?;
    JsFuture::from(text)
        .await
        .map_err(|e| format!("{e:?}"))?
        .as_string()
        .ok_or_else(|| "réponse non textuelle".to_string())
}

pub async fn get_value(url: &str) -> Result<Value, String> {
    let text = request(url, "GET", None, None).await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    let text = request(url, "GET", None, None).await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn post_json_value(url: &str, payload: &Value) -> Result<Value, String> {
    let body = JsValue::from_str(&payload.to_string());
    let text = request(url, "POST", Some(&body), Some("application/json")).await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn post_form_urlencoded(url: &str, body: &str) -> Result<Value, String> {
    let body = JsValue::from_str(body);
    let text = request(
        url,
        "POST",
        Some(&body),
        Some("application/x-www-form-urlencoded"),
    )
    .await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn post_form_data(url: &str, form: &web_sys::FormData) -> Result<Value, String> {
    let body: JsValue = form.clone().into();
    let text = request(url, "POST", Some(&body), None).await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn post_empty(url: &str) -> Result<Value, String> {
    let text = request(url, "POST", None, None).await?;
    serde_json::from_str(&text).map_err(|e| format!("JSON invalide: {e}"))
}

pub async fn send_beacon(url: &str, body: Value) -> bool {
    let Some(window) = web_sys::window() else { return false };
    let navigator = window.navigator();
    let Ok(send_beacon) = js_sys::Reflect::get(&navigator, &JsValue::from_str("sendBeacon")) else {
        return false;
    };
    if send_beacon.is_undefined() || send_beacon.is_null() {
        return false;
    }
    let Ok(blob_ctor) = js_sys::Reflect::get(&window, &JsValue::from_str("Blob"))
        .and_then(|c| c.dyn_into::<js_sys::Function>().map_err(|_| JsValue::NULL))
    else {
        return false;
    };
    let parts = js_sys::Array::new();
    parts.push(&JsValue::from_str(&body.to_string()));
    let options = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &options,
        &JsValue::from_str("type"),
        &JsValue::from_str("application/json"),
    );
    let Ok(blob) = js_sys::Reflect::construct(&blob_ctor, &js_sys::Array::of2(&parts, &options))
    else {
        return false;
    };
    let Ok(f) = send_beacon.dyn_into::<js_sys::Function>() else {
        return false;
    };
    f.call2(&navigator, &JsValue::from_str(url), &blob)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}
