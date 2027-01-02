use crate::app::{AppState, Local, Panel, PointPanelState};
use crate::dom;
use crate::geo::LngLat;
use crate::models::*;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn PhotoGallery(photos: Vec<Photo>) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let list_for_click = photos.clone();
    let items: Vec<_> = photos
        .into_iter()
        .enumerate()
        .map(|(index, photo)| {
            let photos = list_for_click.clone();
            let state = state.clone();
            let thumb = photo.thumb_url().unwrap_or_default();
            view! {
                <button type="button" class="vi-photo-thumb" aria-label=format!("Voir la photo {}", index + 1)
                    on:click=move |ev| {
                        ev.stop_propagation();
                        state.lightbox.set(Some((photos.clone(), index)));
                    }>
                    <img src=thumb alt="Photo du signalement" loading="lazy" />
                </button>
            }
        })
        .collect::<Vec<_>>();
    let count = list_for_click.len();
    view! {
        <div class="vi-photo-strip">{items}</div>
        {(count > 1).then(|| view! { <span class="vi-photo-count">{format!("{count} photos")}</span> })}
    }
}

fn reply_view(state: Local<AppState>, reply: ContributionReply, report_id: i32, depth: usize) -> AnyView {
    let id = reply.id;
    let indent = (depth.min(6) * 2) as i32;
    let photos = reply.photos();
    let has_photos = !photos.is_empty();
    let children: Vec<AnyView> = reply
        .replies
        .clone()
        .into_iter()
        .map(|child| reply_view(state.clone(), child, report_id, depth + 1))
        .collect();
    let author = if reply.user_name.is_empty() { "Anonyme".to_string() } else { reply.user_name.clone() };
    let comment = reply.comment.clone();
    let timeago = reply.timeago.clone();
    let state_click = state.clone();
    view! {
        <div style=format!("padding: 0.5rem; margin-left: {indent}rem; border-left: 2px solid #2563eb; margin-top: 0.5rem; display: flex; justify-content: space-between; align-items: flex-start;")>
            <div style="flex: 1; min-width: 0;">
                <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                    <span style="font-weight: bold;">{author}</span>
                    {(!timeago.is_empty()).then(|| view! { <span style="margin-left: 0.5rem;">{timeago}</span> })}
                </div>
                <div style="margin-top: 0.25rem; font-size: small;">
                    <div>{comment}</div>
                    {has_photos.then(|| view! { <div style="margin-top: 0.25rem;"><PhotoGallery photos=photos /></div> })}
                </div>
            </div>
            <button type="button" class="vi-icon-button" aria-label="Répondre"
                on:click=move |ev| {
                    ev.stop_propagation();
                    state_click.open_reply(report_id, Some(id));
                }>
                <span class="material-icons" style="font-size: 1.25rem;">reply</span>
            </button>
        </div>
        {children}
    }
    .into_any()
}

#[component]
fn ContributionRow(contribution: Contribution) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let report_id = contribution.report_id;
    let comment_id = contribution.id;
    let photos = contribution.photos();
    let has_photos = !photos.is_empty();
    let replies: Vec<AnyView> = contribution
        .replies
        .clone()
        .into_iter()
        .map(|reply| reply_view(state.clone(), reply, report_id, 1))
        .collect();
    let enabled = contribution.enabled;
    let name = contribution.name.clone();
    let created_at = contribution.created_at.clone();
    let user_name = contribution.user_name.clone();
    let timeago = contribution.timeago.clone();
    let comment = contribution.comment.clone();
    let state_toggle = state.clone();
    let state_reply = state.clone();
    let state_click = state.clone();
    view! {
        <div style=format!("padding: 0.5rem; border-bottom: 1px solid var(--vi-border, #e5e7eb); opacity: {};", if enabled { "1" } else { "0.5" })>
            <div style="display: flex; margin: 0.25rem 0; cursor: pointer;"
                on:click=move |_| {
                    let state = state_click.clone();
                    spawn_local(async move {
                        state.open_report(report_id);
                        let url = format!("/segment_panel/id/{report_id}");
                        if let Ok(data) = crate::api::get_json::<SegmentData>(&url).await {
                            if let Some(coords) = extract_geom_coords(&data.geom_json) {
                                if let Some(map) = state.map() {
                                    map.fit_coords(&coords, 80.0);
                                }
                            }
                        }
                    });
                }>
                <div style="align-content: start; width: 100%;">
                    <div style="display: flex; flex-direction: row; justify-content: space-between;">
                        <div style="display: flex;">
                            <div style="font-size: small;">{created_at}</div>
                            <div style="font-size: small; margin-left: 0.25rem;">{format!("({user_name})")}</div>
                        </div>
                        <div style="font-size: small; margin-right: 0.5rem;">{timeago}</div>
                    </div>
                    <div style="font-weight: bold; font-size: small;">{name}</div>
                    <div style="display: flex; flex-direction: row; align-items: center; justify-content: space-between;">
                        <div style="display: flex; flex-direction: column; gap: 0.25rem; min-width: 0;">
                            <div style="font-size: small; color: var(--vi-text, #4b5563);">{comment}</div>
                            {has_photos.then(|| view! { <PhotoGallery photos=photos.clone() /> })}
                        </div>
                        <div style="display: flex; flex-direction: row; align-items: center;">
                            <button type="button" class="vi-icon-button"
                                title=if enabled { "Masquer de la carte" } else { "Afficher sur la carte" }
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    let state = state_toggle.clone();
                                    spawn_local(async move {
                                        if let Ok(result) = crate::api::post_empty(&format!("/report/toggle/{report_id}")).await {
                                            if result.get("success").and_then(|v| v.as_bool()) == Some(true) {
                                                state.reload_report_tiles();
                                                state.load_info(state.info_expanded.get_untracked()).await;
                                            } else {
                                                let msg = result.get("error").and_then(|v| v.as_str()).unwrap_or("Erreur inconnue");
                                                let _ = dom::window().alert_with_message(&format!("Erreur: {msg}"));
                                            }
                                        }
                                    });
                                }>
                                <span class="material-icons" style="font-size: 1.25rem;">
                                    {if enabled { "visibility_off" } else { "visibility" }}
                                </span>
                            </button>
                            <button type="button" class="vi-icon-button" style="margin-left: 0.5rem;"
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    state_reply.open_reply(report_id, comment_id);
                                }>
                                <span class="material-icons" style="font-size: 1.25rem;">reply</span>
                            </button>
                        </div>
                    </div>
                </div>
            </div>
            {replies}
        </div>
    }
}

#[component]
pub fn InfoPanel() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let state_header = state.clone();
    view! {
        {move || {
            let expanded = state.info_expanded.get();
            let data = state.info.get();
            if expanded {
                let contributions = data
                    .as_ref()
                    .map(|d| d.contributions.clone())
                    .unwrap_or_default();
                view! {
                    <div id="info_panel_up" style="position: absolute; width: 100%; height: 40%; max-width: 500px; background-color: var(--vi-surface,white); z-index: 10; bottom: 0; border-radius: 0.5rem; display: flex; flex-direction: column;">
                        <img id="spinner" style="z-index: 30; bottom: 2rem; margin-left: auto; margin-right: auto; left: 0; right: 0; display: none;" src="/pub/bars.svg" />
                        <div id="info_panel_up_header" style="width: 100%; height: 1.75rem; flex-shrink: 0; display: flex; justify-content: center; cursor: pointer;"
                            on:click={
                                let state = state.clone();
                                move |_| state.info_expanded.set(false)
                            }>
                            <div style="text-transform: uppercase; font-weight: bold;">"Contributions dans cette zone"</div>
                            <div style="position: absolute; right: 0.5rem; top: 0;">"▼"</div>
                        </div>
                        <div style="overflow: auto; flex: 1;">
                            {contributions.into_iter().map(|c| view! { <ContributionRow contribution=c /> }).collect_view()}
                        </div>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div id="info_panel_down" style="position: absolute; height: 3rem; width: 100%; max-width: 500px; background-color: var(--vi-surface,white); z-index: 10; bottom: 0; border-radius: 0.5rem;">
                        <img id="spinner" style="z-index: 30; bottom: 2rem; margin-left: auto; margin-right: auto; left: 0; right: 0; display: none;" src="/pub/bars.svg" />
                        <div id="info_panel_down_header" style="width: 100%; height: 1.75rem; display: flex; justify-content: center; cursor: pointer;"
                            on:click={
                                let state = state_header.clone();
                                move |_| {
                                    let state = state.clone();
                                    spawn_local(async move {
                                        state.load_info(true).await;
                                    });
                                }
                            }>
                            <div style="text-transform: uppercase; font-weight: bold;">"Contributions dans cette zone"</div>
                            <div style="position: absolute; right: 0.5rem;">"▲"</div>
                        </div>
                        <div style="overflow: auto; height: 100%;"><hr /></div>
                    </div>
                }.into_any()
            }
        }}
    }
}

#[component]
fn RoadWorkPanel(ids: Vec<i64>) -> impl IntoView {
    let loaded = RwSignal::new(false);
    let works = RwSignal::new(Vec::<RoadWork>::new());
    let error = RwSignal::new(false);
    let ids_string = ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",");
    Effect::new(move |_| {
        if loaded.get_untracked() {
            return;
        }
        loaded.set(true);
        let ids_string = ids_string.clone();
        spawn_local(async move {
            let url = format!("/road_work_details?ids={ids_string}");
            match crate::api::get_value(&url).await {
                Ok(value) => works.set(parse_works_response(value)),
                Err(_) => error.set(true),
            }
        });
    });
    view! {
        <div id="road_work_panel" style="border-top: 1px solid var(--vi-border, #e5e7eb); padding-top: 0.75rem;">
            <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0 0.75rem 0.5rem;">
                <img src="/pub/road-work.png" alt="" style="width: 2rem; height: 2rem; flex-shrink: 0;" />
                <div style="flex: 1; min-width: 0;">
                    <div style="text-transform: uppercase; font-weight: bold;">"Travaux"</div>
                    <div id="road_work_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                        {move || {
                            if error.get() {
                                "".to_string()
                            } else if !loaded.get() || works.get().is_empty() && !error.get() {
                                if loaded.get() { "".to_string() } else { "Chargement…".to_string() }
                            } else {
                                let groups = group_works(&works.get());
                                let streets: Vec<String> = groups.iter().flat_map(|g| g.streets.clone()).collect::<std::collections::HashSet<_>>().into_iter().collect();
                                if streets.is_empty() {
                                    "Zone de travaux".to_string()
                                } else if streets.len() == 1 {
                                    streets[0].clone()
                                } else {
                                    format!("{} rues concernées", streets.len())
                                }
                            }
                        }}
                    </div>
                </div>
            </div>
            <div id="road_work_content" style="padding: 0 0.75rem 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
                {move || {
                    if !loaded.get() {
                        view! { <div style="display: flex; justify-content: center; padding: 0.5rem;"><img src="/pub/bars.svg" alt="Chargement" style="height: 1.5rem;" /></div> }.into_any()
                    } else if error.get() {
                        view! { <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">"Impossible de charger les détails des travaux."</div> }.into_any()
                    } else {
                        let groups = group_works(&works.get());
                        if groups.is_empty() {
                            view! { <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">"Aucun détail disponible à cet endroit."</div> }.into_any()
                        } else {
                            groups.into_iter().map(|group| {
                                let (label, color, icon) = impact_label(&group.impact);
                                let kind = work_kind_label(&group.kind);
                                let streets = if group.streets.is_empty() { "Rue non précisée".to_string() } else { group.streets.join(", ") };
                                let dates = date_range_label(group.start_date.as_deref(), group.end_date.as_deref());
                                view! {
                                    <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem;">
                                        <div style="display: flex; align-items: center; gap: 0.5rem;">
                                            <span style="font-size: 1.1rem; line-height: 1;">{icon}</span>
                                            <div style=format!("font-weight: bold; color: {color}; flex: 1;")>{label}</div>
                                            <div style="font-size: x-small; text-transform: uppercase; color: var(--vi-text-muted, #6b7280);">{kind}</div>
                                        </div>
                                        <div style="margin-top: 0.375rem; font-size: small;">
                                            <div>{format!("📍 {streets}")}</div>
                                            <div style="margin-top: 0.125rem;">{format!("📅 {dates}")}</div>
                                            <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">
                                                {format!("Source : {}", group.source_name)}
                                            </div>
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                }}
            </div>
        </div>
    }
}

#[component]
pub fn PointPanel(panel_state: PointPanelState) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let coords = panel_state.coords;
    let data = RwSignal::new(panel_state.data.clone());
    let loading = RwSignal::new(panel_state.data.is_none());
    let initial_name = panel_state.name.clone();
    let initial_name_header = initial_name.clone();
    if panel_state.data.is_none() {
        spawn_local(async move {
            let url = format!("/point_panel_lng_lat/{}/{}", coords.lng, coords.lat);
            if let Ok(fetched) = crate::api::get_json::<PointData>(&url).await {
                data.set(Some(fetched));
            }
            loading.set(false);
        });
    }

    let state_route = state.clone();
    let state_report = state.clone();
    let state_cancel = state.clone();
    let road_work_ids = panel_state.road_work_ids.clone();
    let coords_report = coords;
    let report_action = move || {
        let state = state_report.clone();
        spawn_local(async move {
            state.remove_start_marker();
            state.remove_end_marker();
            if let Some(map) = state.map() {
                map.remove_layer("selected");
                map.remove_layer("selected-outline");
                map.remove_source("selected");
                map.remove_source("selected-outline");
            }
            state.is_reporting.set(true);
            state.reporting_segment.set(Some(coords_report));
            state.first_click.set(Some(coords_report));
            crate::app::select(state.clone(), coords_report, Vec::new()).await;
        });
    };

    view! {
        <div id="point_panel" class="vi-panel">
            <div id="point_header" style=move || {
                let has_header = data.get().as_ref().map(|d| !d.name.is_empty() || d.category.as_deref().map(|c| !c.is_empty()).unwrap_or(false)).unwrap_or(!initial_name_header.is_empty());
                if has_header { "display: block; padding: 0.5rem 0.75rem 0.25rem;" } else { "display: none; padding: 0.5rem 0.75rem 0.25rem;" }
            }>
                <div id="point_name" style="font-size: small; font-weight: bold; line-height: 1.25;">
                    {move || {
                        let initial = initial_name.clone();
                        data.get().map(|d| d.name).unwrap_or(initial)
                    }}
                </div>
                <div id="point_category" style=move || {
                    let visible = data.get().and_then(|d| d.category).map(|c| !c.is_empty()).unwrap_or(false);
                    format!("display: {}; font-size: small; line-height: 1.25; color: var(--vi-text-muted, #6b7280);", if visible { "block" } else { "none" })
                }>
                    {move || data.get().and_then(|d| d.category).unwrap_or_default()}
                </div>
            </div>
            <div id="point_details" style="display: flex; flex-direction: column; gap: 0.125rem; padding: 0 0.75rem;">
                {move || {
                    data.get().map(|d| d.details).unwrap_or_default().into_iter().map(|detail| {
                        let url = safe_url(detail.url.as_deref());
                        let is_web = url.as_deref().map(|u| u.starts_with("http")).unwrap_or(false);
                        let display = if is_web { truncate(&detail.value, 50) } else { detail.value.clone() };
                        let link_url = url.clone();
                        let title_attr = link_url.clone();
                        view! {
                            <div style="display: flex; align-items: baseline; gap: 0.35rem; font-size: small; line-height: 1.25;">
                                <span style="flex-shrink: 0;">{detail.icon}</span>
                                <div style="min-width: 0;">
                                    <span style="color: var(--vi-text-muted, #6b7280);">{format!("{} : ", detail.label)}</span>
                                    {match link_url {
                                        Some(href) => view! { <a href=href.clone() target=is_web.then_some("_blank") rel=is_web.then_some("noopener noreferrer") title=title_attr.clone() style="color: inherit; text-decoration: underline;">{display}</a> }.into_any(),
                                        None => view! { <span style="white-space: pre-line;">{display}</span> }.into_any(),
                                    }}
                                </div>
                            </div>
                        }
                    }).collect_view()
                }}
            </div>
            <div id="snow_details" style=move || {
                let visible = data.get().and_then(|d| d.snow).map(|s| !s.quantity.is_empty()).unwrap_or(false);
                format!("display: {}; margin: 0.5rem 0.75rem 0; padding: 0.5rem 0.6rem; border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; background: var(--vi-surface-alt, rgba(148, 163, 184, 0.1));", if visible { "block" } else { "none" })
            }>
                {move || data.get().and_then(|d| d.snow).map(|snow| view! {
                    <>
                        <div style="display: flex; align-items: center; gap: 0.35rem; font-size: small; font-weight: bold; line-height: 1.25;">
                            <span style="flex-shrink: 0;">"❄️"</span>
                            <span>{format!("Neige au sol : {}", snow.quantity)}</span>
                        </div>
                        <div style="display: flex; flex-direction: column; gap: 0.125rem; margin-top: 0.25rem; font-size: small; line-height: 1.25;">
                            <div><span style="color: var(--vi-text-muted, #6b7280);">"Mesure :"</span>{format!(" {}", snow.measured_at)}</div>
                            <div><span style="color: var(--vi-text-muted, #6b7280);">"Source :"</span>{format!(" {}", snow.source)}</div>
                        </div>
                    </>
                })}
            </div>
            {(!road_work_ids.is_empty()).then(|| view! { <RoadWorkPanel ids=road_work_ids.clone() /> })}
            <div style="display: flex; flex-direction: row; justify-content: center; margin-top: 0.5rem;">
                <button type="button" class="vi-primary-button"
                    on:click=move |_| {
                        let state = state_route.clone();
                        if state.end_pos.get_untracked().is_none() {
                            state.set_end_marker(Some(coords));
                        }
                        state.start_route(false);
                    }>
                    <img src="/pub/directions.png" alt="" style="width: 1rem; height: 1rem; margin-right: 0.25rem;" />"itinéraire"
                </button>
                <button type="button" class="vi-primary-button" on:click=move |_| report_action()>
                    <span style="margin-right: 0.25rem;">"⚠️"</span>"signaler"
                </button>
            </div>
            <div style="display: flex; flex-direction: row; justify-content: center; margin-top: 0.5rem;">
                <button type="button" class="vi-primary-button" on:click=move |_| state_cancel.clear()>"annuler"</button>
            </div>
        </div>
    }
}

#[component]
pub fn SnowRemovalPanel(ids: Vec<String>, coords: Option<LngLat>) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let loaded = RwSignal::new(false);
    let segments = RwSignal::new(Vec::<SnowSegment>::new());
    let error = RwSignal::new(false);
    let snow = RwSignal::new(None::<SnowInfo>);
    let ids_query = parse_snow_detail_ids(&ids);
    Effect::new(move |_| {
        if loaded.get_untracked() {
            return;
        }
        loaded.set(true);
        let ids = ids.clone();
        let ids_query = ids_query.clone();
        spawn_local(async move {
            if ids.is_empty() {
                error.set(true);
                return;
            }
            let url = format!("/snow_removal_details?ids={ids_query}");
            match crate::api::get_json::<serde_json::Value>(&url).await {
                Ok(value) => {
                    let list = value
                        .get("segments")
                        .cloned()
                        .and_then(|v| serde_json::from_value::<Vec<SnowSegment>>(v).ok())
                        .unwrap_or_default();
                    segments.set(list);
                }
                Err(_) => error.set(true),
            }
        });
        if let Some(coords) = coords {
            spawn_local(async move {
                let url = format!("/point_panel_lng_lat/{}/{}", coords.lng, coords.lat);
                if let Ok(point) = crate::api::get_json::<PointData>(&url).await {
                    snow.set(point.snow);
                }
            });
        }
    });
    let state_close = state.clone();
    view! {
        <div id="snow_removal_panel" class="vi-panel">
            <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                <img src="/pub/snow.png" alt="" style="width: 2rem; height: 2rem; flex-shrink: 0;" />
                <div style="flex: 1; min-width: 0;">
                    <div style="text-transform: uppercase; font-weight: bold;">"Déneigement"</div>
                    <div id="snow_removal_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                        {move || {
                            if !loaded.get() { return "Chargement…".to_string(); }
                            if error.get() { return "".to_string(); }
                            let groups = group_snow_segments(&segments.get());
                            if groups.is_empty() { return "".to_string(); }
                            let places: std::collections::HashSet<String> = groups.iter().map(snow_place).filter(|p| !p.is_empty()).collect();
                            match places.len() {
                                0 => "Tronçon de rue".to_string(),
                                1 => places.into_iter().next().unwrap(),
                                n => format!("{n} emplacements concernés"),
                            }
                        }}
                    </div>
                </div>
            </div>
            <div id="snow_removal_content" style="padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
                {move || {
                    if !loaded.get() {
                        view! { <div style="display: flex; justify-content: center; padding: 0.5rem;"><img src="/pub/bars.svg" alt="Chargement" style="height: 1.5rem;" /></div> }.into_any()
                    } else if error.get() && segments.get().is_empty() {
                        view! { <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">"Impossible de charger les détails du déneigement."</div> }.into_any()
                    } else {
                        let groups = group_snow_segments(&segments.get());
                        if groups.is_empty() {
                            view! { <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">"Aucun détail disponible à cet endroit."</div> }.into_any()
                        } else {
                            groups.into_iter().map(|group| {
                                let status = snow_status(&group);
                                let label = status.label.clone();
                                let color = status.color;
                                let icon = status.icon;
                                let place = snow_place(&group);
                                let place = if place.is_empty() { "Emplacement non précisé".to_string() } else { place };
                                let between = group.details.as_ref().and_then(|d| d.between.clone());
                                let sides = group.details.as_ref().map(|d| d.sides.clone()).unwrap_or_default();
                                let nearby = (group.kind == "light" || group.kind == "operation")
                                    && group.street.is_some()
                                    && group.street != group.name;
                                let street = group.street.clone().unwrap_or_default();
                                let parking = group.detail.clone();
                                let is_quebec = group.city == "quebec";
                                let infoneige_url = format!("https://www.infoneige.ca/vdm/polylineInfo.php?u=&id={}&w={}", group.snow_id, 1024);
                                view! {
                                    <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem;">
                                        <div style="display: flex; align-items: center; gap: 0.5rem;">
                                            <span style="font-size: 1.1rem; line-height: 1;">{icon}</span>
                                            <div style=format!("font-weight: bold; color: {color}; flex: 1;")>{label}</div>
                                        </div>
                                        <div style="margin-top: 0.375rem; font-size: small;">
                                            <div>{format!("📍 {place}")}</div>
                                            {between.map(|b| view! { <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">{capitalize_first(&b)}</div> })}
                                            {(!sides.is_empty()).then(|| view! {
                                                <div style="display: flex; flex-direction: column; gap: 0.375rem; margin-top: 0.5rem;">
                                                    {sides.into_iter().map(|side| view! {
                                                        <div style="padding-top: 0.375rem; border-top: 1px dashed var(--vi-border, #e5e7eb);">
                                                            <div style="font-weight: 600;">{capitalize_first(&side.side)}</div>
                                                            <div>{capitalize_first(&side.status)}{side.schedule.map(|s| format!(" — {}", capitalize_first(&s))).unwrap_or_default()}</div>
                                                        </div>
                                                    }).collect_view()}
                                                </div>
                                            })}
                                            {nearby.then(|| view! { <div style="margin-top: 0.125rem;">{format!("📍 À proximité de {street}")}</div> })}
                                            {parking.map(|detail| view! { <div style="margin-top: 0.125rem;">{format!("Stationnement : {detail}")}</div> })}
                                            {if is_quebec {
                                                view! {
                                                    <>
                                                        <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">"Source : Ville de Québec — Info-Déneigement (CC BY 4.0)"</div>
                                                        <a href="https://www.ville.quebec.qc.ca/citoyens/deneigement/info-deneigement.aspx" target="_blank" rel="noopener noreferrer" style="display: inline-block; margin-top: 0.375rem; color: var(--vi-link, #1a73e8);">"Voir la carte Info-Déneigement"</a>
                                                    </>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <>
                                                        <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">"Source : Info Neige (infoneige.ca) — Ville de Montréal (CC BY 4.0)"</div>
                                                        <a href=infoneige_url target="_blank" rel="noopener noreferrer" style="display: inline-block; margin-top: 0.375rem; color: var(--vi-link, #1a73e8);">"Voir les détails sur Info Neige"</a>
                                                    </>
                                                }.into_any()
                                            }}
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                }}
            </div>
            <div id="snow_removal_snow" style=move || {
                let visible = snow.get().map(|s| !s.quantity.is_empty()).unwrap_or(false);
                format!("display: {}; margin: 0 0.75rem 0.75rem; padding: 0.5rem 0.6rem; border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; background: var(--vi-surface-alt, rgba(148, 163, 184, 0.1));", if visible { "block" } else { "none" })
            }>
                {move || snow.get().map(|snow| view! {
                    <>
                        <div style="display: flex; align-items: center; gap: 0.35rem; font-size: small; font-weight: bold; line-height: 1.25;">
                            <span style="flex-shrink: 0;">"❄️"</span>
                            <span>{format!("Neige au sol : {}", snow.quantity)}</span>
                        </div>
                        <div style="display: flex; flex-direction: column; gap: 0.125rem; margin-top: 0.25rem; font-size: small; line-height: 1.25;">
                            <div><span style="color: var(--vi-text-muted, #6b7280);">"Mesure :"</span>{format!(" {}", snow.measured_at)}</div>
                            <div><span style="color: var(--vi-text-muted, #6b7280);">"Source :"</span>{format!(" {}", snow.source)}</div>
                        </div>
                    </>
                })}
            </div>
            <div style="display: flex; justify-content: center; padding: 0 0.75rem 0.75rem;">
                <button type="button" class="vi-primary-button" on:click=move |_| {
                    state_close.info_expanded.set(false);
                    state_close.set_panel(Panel::Info);
                }>"fermer"</button>
            </div>
        </div>
    }
}

#[derive(Clone)]
struct LayerDef {
    id: &'static str,
    layer_ids: &'static str,
    icon: &'static str,
    label: &'static str,
}

#[component]
pub fn LayersPanel() -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let defs = vec![
        LayerDef { id: "bike_shop", layer_ids: "bike_shop", icon: "/pub/bike_shop.png", label: "Atelier vélo" },
        LayerDef { id: "bicycle_repair_station", layer_ids: "bicycle_repair_station", icon: "/pub/bicycle_repair_station.png", label: "Station de réparation autonome" },
        LayerDef { id: "drinking_water", layer_ids: "drinking_water", icon: "/pub/drinking_water.png", label: "Eau potable" },
        LayerDef { id: "bike_parking", layer_ids: "bike_parking", icon: "/pub/bicycle-parking.png", label: "Parking vélo" },
        LayerDef { id: "bixi", layer_ids: "bixi", icon: "/pub/bixi.png", label: "Bixi" },
        LayerDef { id: "snow_removal", layer_ids: "snow_removal_casing,snow_removal_in_progress,snow_removal_planned,snow_removal_fill,snow_removal_outline,snow_removal_light", icon: "/pub/snow.png", label: "Déneigement" },
    ];
    let local = dom::local_storage();
    let stored: serde_json::Value = dom::storage_get(&local, "layers")
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::json!({}));
    let initial_checked: Vec<bool> = defs
        .iter()
        .map(|def| {
            stored
                .get(def.id)
                .and_then(|v| v.as_str())
                .map(|v| v != "none")
                .unwrap_or(true)
        })
        .collect();
    let checked = RwSignal::new(initial_checked);
    let defs_for_effect = defs.clone();
    let checked_init = checked.get_untracked();
    Effect::new(move |_| {
        if let Some(map) = state.map() {
            for (i, def) in defs_for_effect.iter().enumerate() {
                let visible = checked_init.get(i).copied().unwrap_or(true);
                for layer in def.layer_ids.split(',') {
                    map.set_layout_visibility(layer.trim(), visible);
                }
            }
        }
    });

    let state_close = state.clone();
    view! {
        <div id="layers" style="position:absolute;width:500px;max-height:50%;overflow:auto;background:var(--vi-surface,white);z-index:20;bottom:0;border-radius:0.5rem;">
            <div style="display:flex;flex-direction:column;margin:0.5rem;">
                {defs.into_iter().enumerate().map(|(i, def)| {
                    let state = state.clone();
                    let id = def.id;
                    let layer_ids = def.layer_ids;
                    view! {
                        <div style="display:flex;flex-direction:row;align-items:center;">
                            <input type="checkbox" style="margin-right:0.5rem;"
                                prop:checked=move || checked.get().get(i).copied().unwrap_or(true)
                                on:change=move |ev| {
                                    let visible = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).map(|i| i.checked()).unwrap_or(false);
                                    if let Some(map) = state.map() {
                                        for layer in layer_ids.split(',') {
                                            map.set_layout_visibility(layer.trim(), visible);
                                        }
                                    }
                                    let local = dom::local_storage();
                                    let mut stored: serde_json::Value = dom::storage_get(&local, "layers")
                                        .and_then(|t| serde_json::from_str(&t).ok())
                                        .unwrap_or(serde_json::json!({}));
                                    if let Some(obj) = stored.as_object_mut() {
                                        obj.insert(id.to_string(), serde_json::Value::String(if visible { "visible" } else { "none" }.into()));
                                    }
                                    dom::storage_set(&local, "layers", &stored.to_string());
                                    checked.update(|values| if i < values.len() { values[i] = visible; });
                                } />
                            <img src=def.icon style="height:1.25rem;width:1.25rem;" alt="" />
                            <div style="margin:0.5rem;">{def.label}</div>
                        </div>
                    }
                }).collect_view()}
                <div style="display:flex;flex-direction:column;margin:0 0.5rem 0.5rem 2.2rem;font-size:0.9em;">
                    <div style="display:flex;align-items:center;"><span style="display:inline-block;height:6px;width:2rem;background:#f472b6;margin-right:0.5rem;"></span>"En cours"</div>
                    <div style="display:flex;align-items:center;"><span style="display:inline-block;height:6px;width:2rem;background:#fce7f3;margin-right:0.5rem;"></span>"Planifié"</div>
                    <div style="display:flex;align-items:center;"><span style="display:inline-block;height:0.7rem;width:0.7rem;border-radius:50%;background:#dc2626;margin:0 0.65rem 0 0.15rem;"></span>"Feu clignotant allumé (Québec)"</div>
                    <div style="display:flex;align-items:center;"><span style="display:inline-block;height:0.7rem;width:0.7rem;border-radius:50%;background:#f97316;margin:0 0.65rem 0 0.15rem;"></span>"Feu clignotant programmé (Québec)"</div>
                    <div style="font-size:smaller;color:var(--vi-text-muted,#6b7280);">"Montréal : Info Neige · Québec : rues associées aux feux clignotants"</div>
                </div>
                <div style="display:flex;flex-direction:row;border-width:2px;border-style:solid;justify-content:center;">
                    <div style="display:flex;flex-direction:column;">
                        <div style="display:flex;justify-content:center;">"largeur:"</div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><img src="/pub/cycleway.png" alt="" /><div style="margin:0.5rem;">"Piste cyclable"</div></div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><img src="/pub/bike_lane.png" alt="" /><div style="margin:0.5rem;">"Bande cyclable"</div></div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><img src="/pub/shared_lane.png" alt="" /><div style="margin:0.5rem;">"Partage de la route"</div></div>
                    </div>
                    <div style="display:flex;flex-direction:column;">
                        <div style="display:flex;justify-content:center;">"couleur:"</div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><div style="height:5px;width:2.5rem;background:#065f46;"></div><div style="margin:0.5rem;">"État normal"</div></div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><div style="height:5px;width:2.5rem;background:#fde047;"></div><div style="margin:0.5rem;">"Problème mineur"</div></div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><div style="height:5px;width:2.5rem;background:#f97316;"></div><div style="margin:0.5rem;">"Piste dangereuse"</div></div>
                        <div style="display:flex;flex-direction:row;align-items:center;"><div style="height:5px;width:2.5rem;background:#b91c1c;"></div><div style="margin:0.5rem;">"Piste Fermée"</div></div>
                    </div>
                </div>
                <div style="display:flex;flex-direction:row;align-items:center;">
                    <img src="/pub/road-work.png" alt="" />
                    <div style="margin:0.5rem;">"Travaux"</div>
                </div>
                <div style="display:flex;justify-content:center;">
                    <button type="button" class="vi-primary-button" on:click=move |_| {
                        state_close.info_expanded.set(false);
                        state_close.set_panel(Panel::Info);
                    }>"fermer"</button>
                </div>
            </div>
        </div>
    }
}
