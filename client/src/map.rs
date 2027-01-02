#![allow(dead_code)]
use crate::geo::{bounds_for_coords, Coord, LngLat};
use crate::models::extract_geom_coords;
use js_sys::{Array, Function, Object, Reflect};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

pub fn js_value<T: serde::Serialize>(value: &T) -> JsValue {
    match serde_json::to_string(value) {
        Ok(text) => js_sys::JSON::parse(&text).unwrap_or(JsValue::UNDEFINED),
        Err(_) => JsValue::UNDEFINED,
    }
}

pub fn js_obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let obj = Object::new();
    for (key, value) in pairs {
        let _ = Reflect::set(&obj, &JsValue::from_str(key), value);
    }
    obj.into()
}

pub fn call(obj: &JsValue, method: &str, args: &[JsValue]) -> JsValue {
    let Ok(func) = Reflect::get(obj, &JsValue::from_str(method)) else {
        return JsValue::UNDEFINED;
    };
    if !func.is_function() {
        return JsValue::UNDEFINED;
    }
    let f: Function = func.unchecked_into();
    if args.is_empty() {
        return f.call0(obj).unwrap_or(JsValue::UNDEFINED);
    }
    if args.len() == 1 {
        return f.call1(obj, &args[0]).unwrap_or(JsValue::UNDEFINED);
    }
    if args.len() == 2 {
        return f.call2(obj, &args[0], &args[1]).unwrap_or(JsValue::UNDEFINED);
    }
    if args.len() == 3 {
        return f.call3(obj, &args[0], &args[1], &args[2]).unwrap_or(JsValue::UNDEFINED);
    }
    if let Ok(apply_fn) = Reflect::get(&f, &JsValue::from_str("apply")).and_then(|v| {
        v.dyn_into::<Function>().map_err(|_| JsValue::NULL)
    }) {
        let arr = Array::new();
        for arg in args {
            arr.push(arg);
        }
        return apply_fn.call2(&f, obj, &arr).unwrap_or(JsValue::UNDEFINED);
    }
    JsValue::UNDEFINED
}

pub fn get(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

pub fn set(obj: &JsValue, key: &str, value: JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), &value);
}

fn maplibre() -> JsValue {
    get(&JsValue::from(js_sys::global()), "maplibregl")
}

pub fn construct(name: &str, args: &Array) -> Result<JsValue, String> {
    let lib = maplibre();
    let ctor = get(&lib, name);
    if !ctor.is_function() {
        return Err(format!("maplibregl.{name} indisponible"));
    }
    let f: Function = ctor.unchecked_into();
    Reflect::construct(&f, args).map_err(|e| format!("{e:?}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapBounds {
    pub sw: LngLat,
    pub ne: LngLat,
}

#[derive(Clone)]
pub struct MapHandle {
    pub map: JsValue,
    pub geolocate: JsValue,
    start_marker: Rc<RefCell<Option<JsValue>>>,
    end_marker: Rc<RefCell<Option<JsValue>>>,
}

impl MapHandle {
    pub fn new(container_id: &str, center: LngLat, zoom: f64) -> Result<Self, String> {
        let center_arr = Array::of2(&JsValue::from_f64(center.lng), &JsValue::from_f64(center.lat));
        let options = js_obj(&[
            ("container", JsValue::from_str(container_id)),
            ("style", JsValue::from_str("/style.json")),
            ("center", center_arr.into()),
            ("zoom", JsValue::from_f64(zoom)),
            ("minZoom", JsValue::from_f64(5.0)),
            ("attributionControl", JsValue::FALSE),
        ]);
        let map = construct("Map", &Array::of1(&options))?;

        // Contrôle de géolocalisation (utilisé par suivre un itinéraire).
        let geo_options = js_obj(&[
            (
                "fitBoundsOptions",
                js_obj(&[("maxZoom", JsValue::from_f64(16.5))]),
            ),
            (
                "positionOptions",
                js_obj(&[("enableHighAccuracy", JsValue::TRUE)]),
            ),
            ("trackUserLocation", JsValue::TRUE),
        ]);
        let geolocate = construct("GeolocateControl", &Array::of1(&geo_options))
            .unwrap_or(JsValue::UNDEFINED);
        let _ = construct("NavigationControl", &Array::new())
            .map(|c| call(&map, "addControl", &[c]));
        if !geolocate.is_undefined() {
            call(&map, "addControl", &[geolocate.clone()]);
        }
        let attribution_options = js_obj(&[("compact", JsValue::TRUE)]);
        if let Ok(attr) = construct("AttributionControl", &Array::of1(&attribution_options)) {
            call(&map, "addControl", &[attr]);
        }

        Ok(Self {
            map,
            geolocate,
            start_marker: Rc::new(RefCell::new(None)),
            end_marker: Rc::new(RefCell::new(None)),
        })
    }

    pub fn on<F: FnMut(JsValue) + 'static>(&self, event: &str, mut f: F) {
        let closure = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| f(event));
        call(
            &self.map,
            "on",
            &[JsValue::from_str(event), closure.into_js_value()],
        );
    }

    pub fn once<F: FnMut(JsValue) + 'static>(&self, event: &str, mut f: F) {
        let closure = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| f(event));
        call(
            &self.map,
            "once",
            &[JsValue::from_str(event), closure.into_js_value()],
        );
    }

    pub fn on_style_load<F: FnMut() + 'static>(&self, mut f: F) {
        let closure = Closure::<dyn FnMut(JsValue)>::new(move |_| f());
        call(
            &self.map,
            "on",
            &[JsValue::from_str("style.load"), closure.into_js_value()],
        );
    }

    pub fn is_loaded(&self) -> bool {
        call(&self.map, "loaded", &[]).as_bool().unwrap_or(false)
    }

    pub fn is_style_loaded(&self) -> bool {
        call(&self.map, "isStyleLoaded", &[]).as_bool().unwrap_or(false)
    }

    pub fn set_projection_globe(&self) {
        let value = js_obj(&[("type", JsValue::from_str("globe"))]);
        call(&self.map, "setProjection", &[value]);
    }

    pub fn get_center(&self) -> LngLat {
        let center = call(&self.map, "getCenter", &[]);
        LngLat::new(
            get(&center, "lng").as_f64().unwrap_or(0.0),
            get(&center, "lat").as_f64().unwrap_or(0.0),
        )
    }

    pub fn get_zoom(&self) -> f64 {
        call(&self.map, "getZoom", &[]).as_f64().unwrap_or(0.0)
    }

    pub fn get_bounds(&self) -> MapBounds {
        let bounds = call(&self.map, "getBounds", &[]);
        let west = call(&bounds, "getWest", &[]).as_f64().unwrap_or(0.0);
        let south = call(&bounds, "getSouth", &[]).as_f64().unwrap_or(0.0);
        let east = call(&bounds, "getEast", &[]).as_f64().unwrap_or(0.0);
        let north = call(&bounds, "getNorth", &[]).as_f64().unwrap_or(0.0);
        MapBounds {
            sw: LngLat::new(west, south),
            ne: LngLat::new(east, north),
        }
    }

    pub fn get_layer(&self, id: &str) -> bool {
        let layer = call(&self.map, "getLayer", &[JsValue::from_str(id)]);
        !layer.is_null() && !layer.is_undefined()
    }

    pub fn get_source(&self, id: &str) -> JsValue {
        call(&self.map, "getSource", &[JsValue::from_str(id)])
    }

    pub fn remove_layer(&self, id: &str) {
        if self.get_layer(id) {
            call(&self.map, "removeLayer", &[JsValue::from_str(id)]);
        }
    }

    pub fn remove_source(&self, id: &str) {
        let source = self.get_source(id);
        if !source.is_null() && !source.is_undefined() {
            call(&self.map, "removeSource", &[JsValue::from_str(id)]);
        }
    }

    pub fn set_layout_property(&self, layer: &str, property: &str, value: JsValue) {
        if self.get_layer(layer) {
            call(
                &self.map,
                "setLayoutProperty",
                &[JsValue::from_str(layer), JsValue::from_str(property), value],
            );
        }
    }

    pub fn set_layout_visibility(&self, layer: &str, visible: bool) {
        self.set_layout_property(
            layer,
            "visibility",
            JsValue::from_str(if visible { "visible" } else { "none" }),
        );
    }

    pub fn set_paint_property(&self, layer: &str, property: &str, value: JsValue) {
        if self.get_layer(layer) {
            call(
                &self.map,
                "setPaintProperty",
                &[JsValue::from_str(layer), JsValue::from_str(property), value],
            );
        }
    }

    pub fn add_source_geojson(&self, id: &str, data: &Value) {
        let options = js_obj(&[
            ("type", JsValue::from_str("geojson")),
            ("data", js_value(data)),
        ]);
        call(&self.map, "addSource", &[JsValue::from_str(id), options]);
    }

    pub fn set_source_data(&self, id: &str, data: &Value) {
        let source = self.get_source(id);
        if !source.is_null() && !source.is_undefined() {
            call(&source, "setData", &[js_value(data)]);
        }
    }

    pub fn set_source_url(&self, id: &str, url: &str) {
        let source = self.get_source(id);
        if !source.is_null() && !source.is_undefined() {
            call(&source, "setUrl", &[JsValue::from_str(url)]);
        }
    }

    pub fn add_layer(&self, layer: &Value, before_id: Option<&str>) {
        let layer_js = js_value(layer);
        match before_id {
            Some(before) => {
                call(&self.map, "addLayer", &[layer_js, JsValue::from_str(before)]);
            }
            None => {
                call(&self.map, "addLayer", &[layer_js]);
            }
        }
    }

    pub fn fit_bounds(&self, bounds: [[f64; 2]; 2], padding: f64, max_zoom: Option<f64>) {
        let sw = Array::of2(&JsValue::from_f64(bounds[0][0]), &JsValue::from_f64(bounds[0][1]));
        let ne = Array::of2(&JsValue::from_f64(bounds[1][0]), &JsValue::from_f64(bounds[1][1]));
        let b = Array::of2(&sw, &ne);
        let mut pairs = vec![
            ("padding", JsValue::from_f64(padding)),
            ("duration", JsValue::from_f64(900.0)),
            ("pitch", JsValue::from_f64(0.0)),
        ];
        if let Some(max) = max_zoom {
            pairs.push(("maxZoom", JsValue::from_f64(max)));
        }
        let options = js_obj(&pairs);
        call(&self.map, "fitBounds", &[b.into(), options]);
    }

    pub fn fit_coords(&self, coords: &[Coord], padding: f64) {
        if let Some(bounds) = bounds_for_coords(coords) {
            self.fit_bounds(bounds, padding, None);
        }
    }

    pub fn fly_to(&self, center: LngLat) {
        let center_arr = Array::of2(&JsValue::from_f64(center.lng), &JsValue::from_f64(center.lat));
        let options = js_obj(&[("center", center_arr.into())]);
        call(&self.map, "flyTo", &[options]);
    }

    pub fn ease_to(&self, pitch: f64, bearing: f64, duration: f64) {
        let options = js_obj(&[
            ("pitch", JsValue::from_f64(pitch)),
            ("bearing", JsValue::from_f64(bearing)),
            ("duration", JsValue::from_f64(duration)),
        ]);
        call(&self.map, "easeTo", &[options]);
    }

    pub fn query_rendered_features(&self, x: f64, y: f64, layers: &[&str]) -> Vec<JsValue> {
        let sw = Array::of2(&JsValue::from_f64(x - 4.0), &JsValue::from_f64(y - 4.0));
        let ne = Array::of2(&JsValue::from_f64(x + 4.0), &JsValue::from_f64(y + 4.0));
        let bbox = Array::of2(&sw, &ne);
        let layer_array = Array::new();
        for layer in layers {
            layer_array.push(&JsValue::from_str(layer));
        }
        let options = js_obj(&[("layers", layer_array.into())]);
        let features = call(&self.map, "queryRenderedFeatures", &[bbox.into(), options]);
        let mut result = Vec::new();
        if let Ok(arr) = features.dyn_into::<Array>() {
            for i in 0..arr.length() {
                result.push(arr.get(i));
            }
        }
        result
    }

    pub fn visible_layers(&self, candidates: &[&str]) -> Vec<&'static str> {
        let mut result = Vec::new();
        for layer in candidates {
            if !self.get_layer(layer) {
                continue;
            }
            let visibility = call(
                &self.map,
                "getLayoutProperty",
                &[JsValue::from_str(layer), JsValue::from_str("visibility")],
            );
            if visibility.as_string().as_deref() == Some("none") {
                continue;
            }
            // Les appels sont statiques : convertir en &'static str via match.
            if let Some(found) = match *layer {
                "report_photo_fan" => Some("report_photo_fan"),
                "report_photo_single" => Some("report_photo_single"),
                "report_photo" => Some("report_photo"),
                "report_fill" => Some("report_fill"),
                "report" => Some("report"),
                "road_work" => Some("road_work"),
                "road_work_line" => Some("road_work_line"),
                "road_work_point" => Some("road_work_point"),
                "snow_removal_in_progress" => Some("snow_removal_in_progress"),
                "snow_removal_planned" => Some("snow_removal_planned"),
                "snow_removal_fill" => Some("snow_removal_fill"),
                "snow_removal_light" => Some("snow_removal_light"),
                _ => None,
            } {
                result.push(found);
            }
        }
        result
    }

    /// Résout les images manquantes du style (sprites et photos de
    /// signalements) avant que MapLibre n'en ait besoin, sans warnings.
    pub fn set_missing_style_image_resolver(&self) {
        install_missing_style_image_resolver(&self.map);
    }

    pub fn has_image(&self, id: &str) -> bool {
        call(&self.map, "hasImage", &[JsValue::from_str(id)])
            .as_bool()
            .unwrap_or(false)
    }

    pub fn add_image(&self, id: &str, image: JsValue, pixel_ratio: f64) {
        let options = js_obj(&[("pixelRatio", JsValue::from_f64(pixel_ratio))]);
        call(&self.map, "addImage", &[JsValue::from_str(id), image, options]);
    }

    pub async fn load_image(&self, url: &str) -> Result<JsValue, String> {
        let result = call(&self.map, "loadImage", &[JsValue::from_str(url)]);
        let promise: js_sys::Promise = result
            .dyn_into()
            .map_err(|_| "loadImage n'a pas retourné de promesse".to_string())?;
        wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .map_err(|e| format!("{e:?}"))
    }

    pub fn get_canvas(&self) -> JsValue {
        call(&self.map, "getCanvas", &[])
    }


    pub fn create_marker_with_element(&self, element: JsValue, pos: LngLat) -> JsValue {
        let options = js_obj(&[("element", element)]);
        let Ok(marker) = construct("Marker", &Array::of1(&options)) else {
            return JsValue::UNDEFINED;
        };
        let lnglat = Array::of2(&JsValue::from_f64(pos.lng), &JsValue::from_f64(pos.lat));
        call(&marker, "setLngLat", &[lnglat.into()]);
        marker
    }

    pub fn add_marker_to_map(&self, marker: &JsValue) {
        call(marker, "addTo", &[self.map.clone()]);
    }
    pub fn create_marker(&self, pos: LngLat, color: &str) -> JsValue {
        let options = js_obj(&[("color", JsValue::from_str(color))]);
        let Ok(marker) = construct("Marker", &Array::of1(&options)) else {
            return JsValue::UNDEFINED;
        };
        let lnglat = Array::of2(&JsValue::from_f64(pos.lng), &JsValue::from_f64(pos.lat));
        call(&marker, "setLngLat", &[lnglat.into()]);
        call(&marker, "addTo", &[self.map.clone()]);
        marker
    }

    pub fn set_marker_lnglat(&self, marker: &JsValue, pos: LngLat) {
        if marker.is_null() || marker.is_undefined() {
            return;
        }
        let lnglat = Array::of2(&JsValue::from_f64(pos.lng), &JsValue::from_f64(pos.lat));
        call(marker, "setLngLat", &[lnglat.into()]);
    }

    pub fn remove_marker(&self, marker: &JsValue) {
        if !marker.is_null() && !marker.is_undefined() {
            call(marker, "remove", &[]);
        }
    }

    pub fn set_start_marker(&self, pos: Option<LngLat>, color: &str, temp: bool) -> Option<LngLat> {
        let mut slot = self.start_marker.borrow_mut();
        if let Some(marker) = slot.take() {
            self.remove_marker(&marker);
        }
        if let Some(pos) = pos {
            let marker = self.create_marker(pos, color);
            if temp {
                let element = call(&marker, "getElement", &[]);
                call(&element, "setAttribute", &[JsValue::from_str("data-temp"), JsValue::from_str("true")]);
            }
            *slot = Some(marker);
            Some(pos)
        } else {
            None
        }
    }

    pub fn update_start_marker_pos(&self, pos: LngLat) {
        let slot = self.start_marker.borrow();
        if let Some(marker) = slot.as_ref() {
            self.set_marker_lnglat(marker, pos);
        }
    }

    pub fn start_marker_is_temp(&self) -> bool {
        let slot = self.start_marker.borrow();
        let Some(marker) = slot.as_ref() else { return false };
        let element = call(marker, "getElement", &[]);
        let attr = call(&element, "getAttribute", &[JsValue::from_str("data-temp")]);
        attr.as_string().as_deref() == Some("true")
            || get(&element, "data-temp").as_string().as_deref() == Some("true")
    }

    pub fn set_end_marker(&self, pos: Option<LngLat>) -> Option<LngLat> {
        let mut slot = self.end_marker.borrow_mut();
        if let Some(marker) = slot.take() {
            self.remove_marker(&marker);
        }
        if let Some(pos) = pos {
            let marker = self.create_marker(pos, "#00f");
            *slot = Some(marker);
            Some(pos)
        } else {
            None
        }
    }

    pub fn move_end_marker(&self, pos: LngLat) {
        let mut slot = self.end_marker.borrow_mut();
        if let Some(marker) = slot.take() {
            self.set_marker_lnglat(&marker, pos);
            *slot = Some(marker);
        } else {
            let marker = self.create_marker(pos, "#00f");
            *slot = Some(marker);
        }
    }

    pub fn remove_end_marker(&self) {
        let mut slot = self.end_marker.borrow_mut();
        if let Some(marker) = slot.take() {
            self.remove_marker(&marker);
        }
    }

    pub fn remove_start_marker(&self) {
        let mut slot = self.start_marker.borrow_mut();
        if let Some(marker) = slot.take() {
            self.remove_marker(&marker);
        }
    }

    pub fn draw_geom_highlight(&self, geom_json: &str, color: &str) {
        if let Some(coords) = extract_geom_coords(geom_json) {
            let mut geojson_coords = Vec::new();
            let mut line = Vec::new();
            for c in coords {
                line.push(Value::from(vec![c[0], c[1]]));
            }
            geojson_coords.push(Value::Array(line));
            let data = serde_json::json!({
                "type": "Feature",
                "properties": {},
                "geometry": {
                    "type": "MultiLineString",
                    "coordinates": geojson_coords
                }
            });
            if self.get_source("selected").is_null() || self.get_source("selected").is_undefined() {
                self.add_source_geojson("selected", &data);
            } else {
                self.set_source_data("selected", &data);
            }
            if !self.get_layer("selected") {
                self.add_layer(
                    &serde_json::json!({
                        "id": "selected",
                        "type": "line",
                        "source": "selected",
                        "paint": {"line-width": 50, "line-color": color, "line-blur": 0, "line-opacity": 0.50}
                    }),
                    Some("Road labels"),
                );
            }
        }
    }

    pub fn clear_selection_layers(&self) {
        for layer in ["selected_safe", "selected_fast", "searched_route", "selected", "selected-outline"] {
            self.remove_layer(layer);
        }
        for source in ["selected_safe", "selected_fast", "searched_route", "selected", "selected-outline"] {
            self.remove_source(source);
        }
    }
}

/// Installe le résolveur d'images manquantes sur une carte MapLibre brute.
pub fn install_missing_style_image_resolver(map: &JsValue) {
    let map = map.clone();
    let map_after = map.clone();
    let resolver = Closure::<dyn FnMut(JsValue) -> js_sys::Promise>::new(move |id: JsValue| {
        let map = map.clone();
        let id = id.as_string().unwrap_or_default();
        wasm_bindgen_futures::future_to_promise(async move {
            if id.is_empty() || call(&map, "hasImage", &[JsValue::from_str(&id)]).as_bool().unwrap_or(false) {
                return Ok(JsValue::UNDEFINED);
            }
            let url = if let Some(rest) = id.strip_prefix("report-photo-fan-") {
                let mut parts = rest.split('-');
                let report = parts.next().unwrap_or("");
                let cache = parts.next().unwrap_or("");
                Some(format!("/report/photo/{report}/fan?v=1&c={cache}"))
            } else if let Some(rest) = id.strip_prefix("report-photo-") {
                let mut parts = rest.split('-');
                let report = parts.next().unwrap_or("");
                let cache = parts.next().unwrap_or("");
                Some(format!("/report/photo/{report}?v=3&c={cache}"))
            } else {
                match id.as_str() {
                    "bike-parking" => Some("/pub/bicycle-parking.png".to_string()),
                    "drinking-water" => Some("/pub/drinking_water.png".to_string()),
                    "bike-shop" => Some("/pub/bike_shop.png".to_string()),
                    "bicycle_repair_station" => Some("/pub/bicycle_repair_station.png".to_string()),
                    "bixi" => Some("/pub/bixi.png".to_string()),
                    "snow" => Some("/pub/snow-margin.png".to_string()),
                    "oneway" => Some("/pub/oneway.png".to_string()),
                    _ => None,
                }
            };
            if let Some(url) = url {
                let result = call(&map, "loadImage", &[JsValue::from_str(&url)]);
                if let Ok(promise) = result.dyn_into::<js_sys::Promise>() {
                    if let Ok(res) = wasm_bindgen_futures::JsFuture::from(promise).await {
                        if !call(&map, "hasImage", &[JsValue::from_str(&id)]).as_bool().unwrap_or(false) {
                            let data = get(&res, "data");
                            let pixel_ratio = if id.starts_with("report-photo-") { 2.0 } else { 1.0 };
                            let options = js_obj(&[("pixelRatio", JsValue::from_f64(pixel_ratio))]);
                            call(
                                &map,
                                "addImage",
                                &[JsValue::from_str(&id), data, options],
                            );
                        }
                    }
                }
            }
            Ok(JsValue::UNDEFINED)
        })
    });
    call(
        &map_after,
        "setMissingStyleImageResolver",
        &[resolver.into_js_value()],
    );
}
