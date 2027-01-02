use crate::app::{AppState, Panel, SegmentPanelState, Local};
use crate::photo;
use leptos::prelude::*;
use leptos::html;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

#[derive(Clone)]
pub struct PickedFile {
    pub file: web_sys::File,
    pub url: String,
    pub name: String,
}

#[derive(Clone)]
pub struct PhotoPickerController {
    pub items: Rc<RefCell<Vec<PickedFile>>>,
    pub previews: RwSignal<Vec<(usize, String)>>,
    input: Rc<RefCell<Option<web_sys::HtmlInputElement>>>,
    pub max: usize,
    pub field_name: &'static str,
}

unsafe impl Send for PhotoPickerController {}
unsafe impl Sync for PhotoPickerController {}

impl PhotoPickerController {
    pub fn new(max: usize, field_name: &'static str) -> Self {
        Self {
            items: Rc::new(RefCell::new(Vec::new())),
            previews: RwSignal::new(Vec::new()),
            input: Rc::new(RefCell::new(None)),
            max,
            field_name,
        }
    }

    fn refresh_previews(&self) {
        let list = self
            .items
            .borrow()
            .iter()
            .enumerate()
            .map(|(i, item)| (i, item.url.clone()))
            .collect();
        self.previews.set(list);
    }

    pub fn open(&self, capture: Option<&str>) {
        if let Some(input) = self.input.borrow().as_ref() {
            match capture {
                Some(value) => {
                    let _ = input.set_attribute("capture", value);
                }
                None => {
                    let _ = input.remove_attribute("capture");
                }
            }
            input.click();
        }
    }

    pub fn add_files(&self, files: web_sys::FileList) {
        let mut items = self.items.borrow_mut();
        let remaining = self.max.saturating_sub(items.len());
        for i in 0..files.length() {
            if items.len() >= self.max || i as usize >= remaining {
                break;
            }
            let Some(file) = files.item(i) else { continue };
            let mime = file.type_();
            if !mime.starts_with("image/") {
                continue;
            }
            let url = web_sys::Url::create_object_url_with_blob(
                file.unchecked_ref::<web_sys::Blob>(),
            )
            .unwrap_or_default();
            let name = if file.name().is_empty() { "photo.jpg".into() } else { file.name() };
            items.push(PickedFile { file, url, name });
        }
        drop(items);
        self.refresh_previews();
    }

    pub fn remove(&self, index: usize) {
        let mut items = self.items.borrow_mut();
        if index < items.len() {
            let removed = items.remove(index);
            let _ = web_sys::Url::revoke_object_url(&removed.url);
        }
        drop(items);
        self.refresh_previews();
    }

    pub async fn append_to(&self, form: &web_sys::FormData) {
        let snapshot: Vec<PickedFile> = self.items.borrow().clone();
        for item in snapshot {
            let prepared = prepare_file(&item.file).await;
            let blob: &web_sys::Blob = prepared.unchecked_ref();
            let name = if prepared.name().is_empty() {
                item.name.clone()
            } else {
                prepared.name()
            };
            let _ = form.append_with_blob_and_filename(self.field_name, blob, &name);
        }
    }
}

async fn read_bytes(file: &web_sys::File) -> Option<Vec<u8>> {
    let blob: &web_sys::Blob = file.unchecked_ref();
    let slice = blob.slice_with_i32_and_i32(0, 262144).ok()?;
    let buffer = wasm_bindgen_futures::JsFuture::from(slice.array_buffer()).await.ok()?;
    let array = js_sys::Uint8Array::new(&buffer);
    Some(array.to_vec())
}

async fn prepare_file(file: &web_sys::File) -> web_sys::File {
    let mime = file.type_();
    if !mime.starts_with("image/") || !photo::is_decodable_type(&mime) {
        return file.clone();
    }
    if photo::is_jpeg_mime_or_name(&mime, &file.name()) {
        if let Some(bytes) = read_bytes(file).await {
            if photo::jpeg_orientation(&bytes) != 1 {
                return file.clone();
            }
        }
    }
    // Re-encodage canvas (redimensionnement et compression JPEG).
    let window = crate::dom::window();
    let blob: &web_sys::Blob = file.unchecked_ref();
    let options = web_sys::ImageBitmapOptions::new();
    options.set_image_orientation(web_sys::ImageOrientation::FromImage);
    let bitmap_promise = window.create_image_bitmap_with_blob_and_image_bitmap_options(blob, &options);
    let bitmap_result = match bitmap_promise {
        Ok(promise) => wasm_bindgen_futures::JsFuture::from(promise).await,
        Err(_) => return file.clone(),
    };
    let Ok(bitmap) = bitmap_result else {
        return file.clone();
    };
    let width = js_sys::Reflect::get(&bitmap, &JsValue::from_str("width"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u32;
    let height = js_sys::Reflect::get(&bitmap, &JsValue::from_str("height"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u32;
    let (scaled_w, scaled_h) = photo::scaled_dimensions(width, height, photo::MAX_SIDE);
    if scaled_w == width && scaled_h == height && file.size() <= 1_048_576.0 {
        return file.clone();
    }
    let doc = crate::dom::document();
    let canvas = match doc.create_element("canvas").and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().map_err(|_| JsValue::NULL)) {
        Ok(c) => c,
        Err(_) => return file.clone(),
    };
    canvas.set_width(scaled_w);
    canvas.set_height(scaled_h);
    let ctx = match canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|ctx| ctx.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
    {
        Some(ctx) => ctx,
        None => return file.clone(),
    };
    let _ = js_sys::Reflect::set(&ctx, &JsValue::from_str("fillStyle"), &JsValue::from_str("#ffffff"));
    ctx.fill_rect(0.0, 0.0, scaled_w as f64, scaled_h as f64);
    let draw_fn = js_sys::Reflect::get(&ctx, &JsValue::from_str("drawImage")).unwrap_or(JsValue::UNDEFINED);
    if let Ok(draw) = draw_fn.dyn_into::<js_sys::Function>() {
        let _ = draw.call5(
            &ctx,
            &bitmap,
            &JsValue::from_f64(0.0),
            &JsValue::from_f64(0.0),
            &JsValue::from_f64(scaled_w as f64),
            &JsValue::from_f64(scaled_h as f64),
        );
    }
    let close_fn = js_sys::Reflect::get(&bitmap, &JsValue::from_str("close")).unwrap_or(JsValue::UNDEFINED);
    if let Ok(close) = close_fn.dyn_into::<js_sys::Function>() {
        let _ = close.call0(&bitmap);
    }
    let blob = match blob_from_canvas(&canvas).await {
        Some(blob) => blob,
        None => return file.clone(),
    };
    let name = photo::jpeg_output_name(&file.name());
    let options = web_sys::FilePropertyBag::new();
    options.set_type("image/jpeg");
    let parts = js_sys::Array::of1(blob.as_ref());
    match web_sys::File::new_with_blob_sequence_and_options(&parts.into(), &name, &options) {
        Ok(out) => out,
        Err(_) => file.clone(),
    }
}

async fn blob_from_canvas(canvas: &web_sys::HtmlCanvasElement) -> Option<web_sys::Blob> {
    let (sender, receiver) = futures::channel::oneshot::channel::<Option<web_sys::Blob>>();
    let sender = Rc::new(RefCell::new(Some(sender)));
    let cb = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(move |blob: JsValue| {
        let out = blob.dyn_into::<web_sys::Blob>().ok();
        if let Some(tx) = sender.borrow_mut().take() {
            let _ = tx.send(out);
        }
    });
    let f: &js_sys::Function = cb.as_ref().unchecked_ref();
    canvas
        .to_blob_with_type_and_encoder_options(f, "image/jpeg", &JsValue::from_f64(photo::JPEG_QUALITY))
        .ok()?;
    let result = receiver.await.ok().flatten();
    cb.forget();
    result
}

#[component]
pub fn PhotoPicker(controller: PhotoPickerController) -> impl IntoView {
    let input_ref = NodeRef::<html::Input>::new();
    {
        let controller = controller.clone();
        Effect::new(move |_| {
            if let Some(input) = input_ref.get() {
                *controller.input.borrow_mut() = Some(input);
            }
        });
    }
    let controller_change = controller.clone();
    let controller_click = controller.clone();
    let controller_hidden = controller.clone();
    let controller_previews = controller.clone();
    let add_disabled = {
        let controller = controller.clone();
        move || controller.previews.get().len() >= controller.max
    };
    view! {
        <div class="vi-photo-picker">
            <input node_ref=input_ref type="file" accept="image/*" multiple style="display: none;"
                on:change=move |ev| {
                    if let Some(input) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                        if let Some(files) = input.files() {
                            controller_change.add_files(files);
                        }
                        input.set_value("");
                    }
                } />
            <button type="button" class="vi-photo-add"
                prop:disabled=add_disabled
                on:click=move |_| {
                    let c = controller_click.clone();
                    c.open(None);
                }>
                "Ajouter des photos "
                <span class="vi-photo-add-count">
                    {move || format!("({}/{})", controller.previews.get().len(), controller.max)}
                </span>
            </button>
            <div class="vi-photo-previews" hidden=move || controller_hidden.previews.get().is_empty()>
                {move || controller_previews.previews.get().into_iter().map(|(index, url)| {
                    let controller_remove = controller_previews.clone();
                    view! {
                        <div class="vi-photo-preview">
                            <img src=url alt="Aperçu de la photo" />
                            <button type="button" class="vi-photo-remove" aria-label="Retirer la photo"
                                on:click=move |_| controller_remove.remove(index)>"✕"</button>
                        </div>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

fn geom_to_feature(geom_json: &str) -> Option<serde_json::Value> {
    let geom: serde_json::Value = serde_json::from_str(geom_json).ok()?;
    if geom.get("type").is_some() && geom.get("coordinates").is_some() {
        Some(serde_json::json!({
            "type": "Feature",
            "properties": {},
            "geometry": geom
        }))
    } else if geom.is_array() {
        Some(serde_json::json!({
            "type": "Feature",
            "properties": {},
            "geometry": {"type": "MultiLineString", "coordinates": geom}
        }))
    } else {
        None
    }
}

#[component]
pub fn SegmentPanel(panel_state: SegmentPanelState) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let data_signal = RwSignal::new(panel_state.data.clone());
    let user_name = RwSignal::new(panel_state.data.user_name.clone());
    let comment = RwSignal::new(panel_state.data.comment.clone());
    let controller = PhotoPickerController::new(8, "photos");
    let saving = RwSignal::new(false);

    // Dessin de la géométrie et ajustement des bounds.
    let geometry_version = panel_state.geometry_version;
    Effect::new(move |_| {
        if let Panel::Segment(segment) = state.panel.get() {
            if segment.data.geom_json != data_signal.get_untracked().geom_json {
                data_signal.set(segment.data);
            }
        }
    });
    Effect::new(move |_| {
        let data = data_signal.get();
        let _ = geometry_version;
        let Some(map) = state.map() else { return };
        if data.fit_bounds {
            if let Some(coords) = crate::models::extract_geom_coords(&data.geom_json) {
                let padding = js_sys::Reflect::get(&crate::dom::window(), &JsValue::from_str("innerHeight"))
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(800.0)
                    * 0.12;
                map.fit_coords(&coords, padding);
            }
        }
        if !data.edit {
            if let Some(feature) = geom_to_feature(&data.geom_json) {
                map.remove_layer("selected");
                map.remove_layer("selected-outline");
                map.remove_source("selected");
                map.add_source_geojson("selected", &feature);
                let geometry_type = feature["geometry"]["type"].as_str().unwrap_or("MultiLineString");
                if geometry_type == "Polygon" || geometry_type == "MultiPolygon" {
                    map.add_layer(
                        &serde_json::json!({
                            "id": "selected",
                            "type": "fill",
                            "source": "selected",
                            "paint": {"fill-color": "#0000ff", "fill-opacity": 0.3, "fill-antialias": true}
                        }),
                        Some("Road labels"),
                    );
                    map.add_layer(
                        &serde_json::json!({
                            "id": "selected-outline",
                            "type": "line",
                            "source": "selected",
                            "paint": {"line-width": 2, "line-color": "#0000ff", "line-opacity": 0.8}
                        }),
                        Some("Road labels"),
                    );
                } else {
                    map.add_layer(
                        &serde_json::json!({
                            "id": "selected",
                            "type": "line",
                            "source": "selected",
                            "paint": {"line-width": 50, "line-color": "hsl(205, 100%, 50%)", "line-blur": 0, "line-opacity": 0.50}
                        }),
                        Some("Road labels"),
                    );
                }
            }
        }
    });

    let state_save = state.clone();
    let controller_save = controller.clone();
    let save = move || {
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        let state = state_save.clone();
        let controller = controller_save.clone();
        let data = data_signal.get_untracked();
        let user_name = user_name.get_untracked();
        let comment = comment.get_untracked();
        spawn_local(async move {
            let form = web_sys::FormData::new().ok();
            if let Some(form) = form {
                let _ = form.append_with_str("way_ids", &data.way_ids);
                let _ = form.append_with_str("geom_json", &data.geom_json);
                let _ = form.append_with_str("user_name", &user_name);
                let _ = form.append_with_str("comment", &comment);
                controller.append_to(&form).await;
                let _ = crate::api::post_form_data("/segment_panel", &form).await;
            }
            if let Some(map) = state.map() {
                map.remove_layer("selected");
                map.remove_layer("selected-outline");
                map.remove_source("selected");
            }
            state.remove_start_marker();
            state.remove_end_marker();
            state.segment_start.set(None);
            state.first_click.set(None);
            state.reload_report_tiles();
            state.load_info(true).await;
            saving.set(false);
        });
    };

    let state_cancel = state.clone();
    view! {
        <div id="segment_panel" style="position: absolute; width: 100%; max-height: 50%; overflow: auto; max-width: 500px; background-color: var(--vi-surface,white); z-index: 20; bottom: 0; border-radius: 0.5rem;">
            <img id="spinner" style="z-index: 30; bottom: 2rem; margin-left: auto; margin-right: auto; left: 0; right: 0; display: none;" src="/pub/bars.svg" />
            <div style="padding: 0.5rem; margin: 0.25rem;">
                <form on:submit=move |ev| ev.prevent_default()>
                    {panel_state.data.is_reporting.then(|| view! {
                        <div style="background: #fef3c7; border: 1px solid #fcd34d; border-radius: 0.375rem; padding: 0.5rem; margin-bottom: 0.5rem; font-size: small; color: #92400e;">
                            "Cliquez sur la carte pour étendre en ligne, puis enregistrez."
                        </div>
                    })}
                    <input type="hidden" name="way_ids" value=panel_state.data.way_ids.clone() />
                    <input type="hidden" name="geom_json" value=panel_state.data.geom_json.clone() />
                    <input type="text" name="user_name" style="border: 2px solid; border-color: var(--vi-border, #80808099);" placeholder="Nom"
                        prop:value=move || user_name.get()
                        on:input=move |ev| user_name.set(event_target_value(&ev)) />
                    <textarea rows="4" cols="50" name="comment" style="border: 2px solid; border-color: var(--vi-border, #80808099);" placeholder="Commentaire"
                        prop:value=move || comment.get()
                        on:input=move |ev| comment.set(event_target_value(&ev))></textarea>
                    <div id="photo_picker" style="margin: 0.5rem;">
                        <PhotoPicker controller=controller.clone() />
                    </div>
                    <div style="display: flex; justify-content: center;">
                        <button type="button" class="vi-primary-button"
                            prop:disabled=move || saving.get()
                            on:click=move |_| save()>"Enregistrer"</button>
                        <button type="button" class="vi-primary-button" on:click=move |_| state_cancel.clear()>"annuler"</button>
                    </div>
                </form>
            </div>
        </div>
    }
}
