use crate::app::{AppState, Local, ReplyTarget};
use crate::components::panels::PhotoGallery;
use crate::components::segment::{PhotoPicker, PhotoPickerController};
use crate::models::*;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

fn find_comment_in_replies(replies: &[ContributionReply], id: i32) -> Option<String> {
    for reply in replies {
        if let Some(found) = reply.find_comment(id) {
            return Some(found);
        }
    }
    None
}

#[component]
pub fn ReportPanel(report_id: i32) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let data = RwSignal::new(None::<SegmentData>);
    let error = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    Effect::new(move |_| {
        let _ = version.get();
        spawn_local(async move {
            error.set(false);
            match crate::api::get_json::<SegmentData>(&format!("/segment_panel/id/{report_id}")).await {
                Ok(loaded) => data.set(Some(loaded)),
                Err(_) => error.set(true),
            }
        });
    });
    let state_toggle = state.clone();
    let state_close = state.clone();

    view! {
        <div id="report_panel" class="vi-panel" style="z-index: 25; max-width: 500px;">
            <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                <span class="material-icons" style="font-size: 2rem; color: var(--vi-danger, #b91c1c);">"campaign"</span>
                <div style="flex: 1; min-width: 0;">
                    <div style="text-transform: uppercase; font-weight: bold;">"Signalement"</div>
                    <div id="report_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                        {move || if error.get() { "".to_string() } else { "Conversation".to_string() }}
                    </div>
                </div>
            </div>
            <div id="report_content" style="padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
                {move || {
                    if error.get() {
                        return view! { <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">"Impossible de charger le signalement."</div> }.into_any();
                    }
                    let Some(loaded) = data.get() else {
                        return view! { <div style="display: flex; justify-content: center; padding: 0.5rem;"><img src="/pub/bars.svg" alt="Chargement" style="height: 1.5rem;" /></div> }.into_any();
                    };
                    let street = if !loaded.name.is_empty() { loaded.name.clone() } else { loaded.segment_name.clone() };
                    let photos = loaded.photos();
                    let comment = if loaded.comment.trim().is_empty() { "Aucun commentaire.".to_string() } else { loaded.comment.clone() };
                    let author = if loaded.user_name.is_empty() { "Anonyme".to_string() } else { loaded.user_name.clone() };
                    let enabled = loaded.enabled;
                    let created_at = loaded.created_at.clone();
                    let timeago = loaded.timeago.clone();
                    let replies = loaded.replies.clone();
                    let state_reply = state.clone();
                    let state_reply_root = state.clone();
                    let state_toggle = state_toggle.clone();
                    view! {
                        <div style=format!("padding: 0.5rem; {}", if enabled { "" } else { "opacity: 0.5;" })>
                            <div style="display: flex; margin: 0.25rem 0; cursor: default;">
                                <div style="align-content: start; width: 100%;">
                                    <div style="display: flex; flex-direction: row; justify-content: space-between;">
                                        <div style="display: flex;">
                                            <div style="font-size: small;">{created_at}</div>
                                            <div style="font-size: small; margin-left: 0.25rem;">{format!("({author})")}</div>
                                        </div>
                                        <div style="font-size: small; margin-right: 0.5rem;">{timeago}</div>
                                    </div>
                                    <div style="font-weight: bold; font-size: small;">{street}</div>
                                    <div style="display: flex; flex-direction: row; align-items: center; justify-content: space-between;">
                                        <div style="display: flex; flex-direction: column; gap: 0.25rem; min-width: 0;">
                                            <div style="font-size: small; color: var(--vi-text, #4b5563);">{comment}</div>
                                            {(!photos.is_empty()).then(|| view! { <PhotoGallery photos=photos.clone() /> })}
                                        </div>
                                        <div style="display: flex; flex-direction: row; align-items: center;">
                                            <button type="button" class="vi-icon-button"
                                                title=if enabled { "Masquer de la carte" } else { "Afficher sur la carte" }
                                                on:click=move |_| {
                                                    let state = state_toggle.clone();
                                                    spawn_local(async move {
                                                        if let Ok(result) = crate::api::post_empty(&format!("/report/toggle/{report_id}")).await {
                                                            if result.get("success").and_then(|v| v.as_bool()) == Some(true) {
                                                                state.reload_report_tiles();
                                                                version.update(|v| *v += 1);
                                                            }
                                                        }
                                                    });
                                                }>
                                                <span class="material-icons" style="font-size: 1.25rem;">
                                                    {if enabled { "visibility_off" } else { "visibility" }}
                                                </span>
                                            </button>
                                            <button type="button" class="vi-icon-button" style="margin-left: 0.5rem;"
                                                on:click=move |_| state_reply_root.open_reply(report_id, None)>
                                                <span class="material-icons" style="font-size: 1.25rem;">"reply"</span>
                                            </button>
                                        </div>
                                    </div>
                                </div>
                            </div>
                            <hr style="border: none; border-bottom: 1px solid var(--vi-border, #e5e7eb); margin: 0.5rem 0;" />
                        </div>
                        {(!replies.is_empty()).then(|| view! {
                            <div style="padding: 0 0.5rem 0.5rem;">
                                {replies.into_iter().map(|reply| {
                                    let state = state_reply.clone();
                                    report_reply_view(state, reply, report_id, 1)
                                }).collect_view()}
                            </div>
                        })}
                        <div style="display: flex; justify-content: center; padding: 0 0.5rem 0.5rem;">
                            <button type="button" class="vi-primary-button"
                                on:click=move |_| state_close.report_overlay.set(None)>"fermer"</button>
                        </div>
                    }.into_any()
                }}
            </div>
        </div>
    }
}

fn report_reply_view(state: Local<AppState>, reply: ContributionReply, report_id: i32, depth: usize) -> AnyView {
    let id = reply.id;
    let indent = (depth.min(6) * 2) as i32;
    let photos = reply.photos();
    let has_photos = !photos.is_empty();
    let children: Vec<AnyView> = reply
        .replies
        .clone()
        .into_iter()
        .map(|child| report_reply_view(state.clone(), child, report_id, depth + 1))
        .collect();
    let author = if reply.user_name.is_empty() { "Anonyme".to_string() } else { reply.user_name.clone() };
    let comment = reply.comment.clone();
    let timeago = reply.timeago.clone();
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
                on:click=move |_| state.open_reply(report_id, Some(id))>
                <span class="material-icons" style="font-size: 1.25rem;">"reply"</span>
            </button>
        </div>
        {children}
    }.into_any()
}

#[component]
pub fn ReplyForm(target: ReplyTarget) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let report_id = target.report_id;
    let parent_comment_id = target.parent_comment_id;
    let original_comment = RwSignal::new("Aucun commentaire".to_string());
    let user_name = RwSignal::new(String::new());
    let comment = RwSignal::new(String::new());
    let original_photos = RwSignal::new(Vec::<Photo>::new());
    let loaded = RwSignal::new(false);
    let sending = RwSignal::new(false);
    let controller = PhotoPickerController::new(8, "photos");

    Effect::new(move |_| {
        if loaded.get_untracked() {
            return;
        }
        loaded.set(true);
        spawn_local(async move {
            if let Ok(data) = crate::api::get_json::<SegmentData>(&format!("/segment_panel/id/{report_id}")).await {
                let mut text = if data.comment.is_empty() { "Aucun commentaire".to_string() } else { data.comment.clone() };
                if let Some(parent_id) = parent_comment_id {
                    if parent_id != 0 {
                        if let Some(map) = state.map() {
                            let bounds = map.get_bounds();
                            let url = format!(
                                "/info_panel/up/{}/{}/{}/{}",
                                bounds.sw.lng, bounds.sw.lat, bounds.ne.lng, bounds.ne.lat
                            );
                            if let Ok(info) = crate::api::get_json::<InfoPanelData>(&url).await {
                                for contrib in &info.contributions {
                                    if let Some(found) = find_comment_in_replies(&contrib.replies, parent_id) {
                                        text = found;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                original_comment.set(text);
                user_name.set(data.user_name.clone());
                original_photos.set(data.photos());
            }
        });
    });

    let state_cancel = state.clone();
    let controller_submit = controller.clone();
    let submit = move || {
        if sending.get_untracked() {
            return;
        }
        sending.set(true);
        let state = state_cancel.clone();
        let controller = controller_submit.clone();
        let user_name = user_name.get_untracked();
        let comment = comment.get_untracked();
        spawn_local(async move {
            let form = web_sys::FormData::new().ok();
            if let Some(form) = form {
                let _ = form.append_with_str("report_id", &report_id.to_string());
                if let Some(parent_id) = parent_comment_id {
                    let _ = form.append_with_str("parent_comment_id", &parent_id.to_string());
                }
                let _ = form.append_with_str("user_name", &user_name);
                let _ = form.append_with_str("comment", &comment);
                controller.append_to(&form).await;
                match crate::api::post_form_data("/report/reply", &form).await {
                    Ok(result) => {
                        if result.get("success").and_then(|v| v.as_bool()) == Some(true) {
                            state.reload_report_tiles();
                            state.load_info(true).await;
                        } else {
                            let msg = result.get("error").and_then(|v| v.as_str()).unwrap_or("Erreur inconnue");
                            let _ = crate::dom::window().alert_with_message(&format!("Erreur: {msg}"));
                        }
                    }
                    Err(err) => {
                        let _ = crate::dom::window().alert_with_message(&format!("Erreur de connexion: {err}"));
                    }
                }
            }
            sending.set(false);
        });
    };

    view! {
        <div style="position: absolute; width: 100%; height: 100%; background: var(--vi-surface, white); color: var(--vi-text, #111827); overflow: auto; z-index: 30;">
            <div style="padding: 0.5rem; margin: 0.25rem;">
                <h3 style="margin-bottom: 1rem; text-transform: uppercase;">"Répondre au commentaire"</h3>
                <div style="margin-bottom: 1rem; padding: 0.5rem; background: var(--vi-surface-2, #f3f4f6); border-radius: 0.5rem; border-left: 3px solid #2563eb;">
                    <div style="font-size: small; color: var(--vi-text-muted, #6b7280); font-weight: bold;">"Commentaire original :"</div>
                    <div style="font-size: small; margin-top: 0.25rem; font-style: italic;">
                        {move || format!("\"{}\"", original_comment.get())}
                    </div>
                    <div id="reply_original_photos" style="margin-top: 0.5rem;">
                        {move || {
                            let photos = original_photos.get();
                            (!photos.is_empty()).then(|| view! { <PhotoGallery photos=photos /> })
                        }}
                    </div>
                </div>
                <form id="reply_form" on:submit=move |ev| ev.prevent_default()>
                    <input type="text" name="user_name" style="border: 2px solid; border-color: var(--vi-border, #80808099); width: 100%; margin-bottom: 0.5rem;" placeholder="Nom"
                        prop:value=move || user_name.get()
                        on:input=move |ev| user_name.set(event_target_value(&ev)) />
                    <textarea rows="4" name="comment" style="border: 2px solid; border-color: var(--vi-border, #80808099); width: 100%; margin-bottom: 0.5rem;" placeholder="Votre commentaire"
                        prop:value=move || comment.get()
                        on:input=move |ev| comment.set(event_target_value(&ev))></textarea>
                    <div style="margin: 0.5rem;">
                        <div style="text-transform: uppercase; margin-bottom: 0.25rem;">"Photos (optionnel)"</div>
                        <div id="reply_photo_picker">
                            <PhotoPicker controller=controller.clone() />
                        </div>
                    </div>
                    <div style="display: flex; justify-content: center; gap: 0.5rem; margin-top: 1rem;">
                        <button type="button" class="vi-primary-button"
                            on:click=move |_| state_cancel.clear()>"Annuler"</button>
                        <button type="button" class="vi-primary-button"
                            prop:disabled=move || sending.get()
                            on:click=move |_| submit()>"Envoyer"</button>
                    </div>
                </form>
            </div>
        </div>
    }
}

#[component]
pub fn Lightbox(photos: Vec<Photo>, index: usize) -> impl IntoView {
    let state = expect_context::<Local<AppState>>();
    let current = RwSignal::new(index.min(photos.len().saturating_sub(1)));
    let photos_for_view = photos.clone();
    let count = photos.len();

    {
        let state = state.clone();
        let count = count;
        let photos = photos.clone();
        Effect::new(move |_| {
            let photos = photos.clone();
            let state = state.clone();
            let keydown = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| {
                let Some((photos, idx)) = state.lightbox.get_untracked() else { return };
                match ev.key().as_str() {
                    "Escape" => state.lightbox.set(None),
                    "ArrowLeft" if idx > 0 => state.lightbox.set(Some((photos, idx - 1))),
                    "ArrowRight" if idx + 1 < photos.len() => state.lightbox.set(Some((photos, idx + 1))),
                    _ => {}
                }
            });
            let _ = crate::dom::document().add_event_listener_with_callback(
                "keydown",
                keydown.as_ref().unchecked_ref(),
            );
            keydown.forget();
            let _ = (&photos, count);
        });
    }

    let state_overlay = state.clone();
    let state_close = state.clone();
    let state_prev = state.clone();
    let state_next = state.clone();
    let next_disabled = move || current.get() + 1 >= count;
    let photos_prev = photos.clone();
    let photos_next = photos.clone();
    view! {
        <div id="vi-photo-lightbox" class="vi-lightbox" role="dialog" aria-modal="true"
            on:click=move |ev| {
                if let Some(target) = ev.target() {
                    if target.dyn_ref::<web_sys::Element>().map(|e| e.id() == "vi-photo-lightbox").unwrap_or(false) {
                        state_overlay.lightbox.set(None);
                    }
                }
            }>
            <img class="vi-lightbox-image" alt="Photo du signalement"
                src=move || photos_for_view.get(current.get()).and_then(|p| p.full_url()).unwrap_or_default() />
            <div class="vi-lightbox-counter">
                {move || if count > 1 { format!("{} / {}", current.get() + 1, count) } else { String::new() }}
            </div>
            <button type="button" class="vi-lightbox-close" aria-label="Fermer"
                on:click=move |_| state_close.lightbox.set(None)>"✕"</button>
            {(count > 1).then(|| view! {
                <>
                    <button type="button" class="vi-lightbox-nav vi-lightbox-prev" aria-label="Photo précédente"
                        prop:disabled=move || current.get() == 0
                        on:click=move |_| {
                            let c = current.get_untracked();
                            if c > 0 {
                                current.set(c - 1);
                                state_prev.lightbox.set(Some((photos_prev.clone(), c - 1)));
                            }
                        }>"‹"</button>
                    <button type="button" class="vi-lightbox-nav vi-lightbox-next" aria-label="Photo suivante"
                        prop:disabled=next_disabled
                        on:click=move |_| {
                            let c = current.get_untracked();
                            if c + 1 < count {
                                current.set(c + 1);
                                state_next.lightbox.set(Some((photos_next.clone(), c + 1)));
                            }
                        }>"›"</button>
                </>
            })}
        </div>
    }
}
