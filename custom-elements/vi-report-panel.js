import { getViMain } from '/custom-elements/vi-context.js';
import { showReplyForm } from '/custom-elements/vi-reply-form.js';
import { normalizePhotos } from '/custom-elements/vi-photo-gallery.js';

let html = String.raw;

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function renderReply(reply, depth) {
    const indent = Math.min(depth, 6) * 2;
    const photos = normalizePhotos(reply);
    const author = escapeHtml(reply.user_name || "Anonyme");
    const date = escapeHtml(reply.timeago || "");
    const comment = escapeHtml(reply.comment || "");
    const gallery = photos.length > 0
        ? html`<vi-photo-gallery photos="${escapeHtml(JSON.stringify(photos))}" style="margin-top: 0.25rem;"></vi-photo-gallery>`
        : "";
    const children = (reply.replies || []).map(child => renderReply(child, depth + 1)).join("");
    return html`
        <div style="padding: 0.5rem; margin-left: ${indent}rem; border-left: 2px solid #2563eb; margin-top: 0.5rem; display: flex; justify-content: space-between; align-items: flex-start;">
            <div style="flex: 1; min-width: 0;">
                <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                    <span style="font-weight: bold;">${author}</span>
                    ${date ? `<span style="margin-left: 0.5rem;">${date}</span>` : ""}
                </div>
                <div style="margin-top: 0.25rem; font-size: small;">
                    <div>${comment}</div>
                    ${gallery}
                </div>
            </div>
            <md-icon-button class="report-reply-button" data-reply-id="${escapeHtml(reply.id)}" style="--md-icon-button-icon-size: 1.25rem;" aria-label="Répondre à ${author}">
                <span class="material-icons" style="font-size: 1.25rem;">reply</span>
            </md-icon-button>
        </div>
        ${children}
    `;
}

/**
 * Panneau de détail d'un signalement.
 *
 * Ouvert au clic sur une contribution de la liste ou directement sur le
 * signalement affiché sur la carte. Le panneau se superpose à la liste des
 * contributions : le bouton Fermer le retire et laisse la liste intacte.
 */
export default class ReportPanel extends HTMLElement {
    constructor(reportId) {
        super();
        this.reportId = reportId;
    }

    connectedCallback() {
        // Un seul panneau de signalement à la fois.
        document.querySelectorAll("vi-report-panel").forEach(panel => {
            if (panel !== this) panel.remove();
        });

        this.innerHTML = html`
            <div id="report_panel" class="vi-panel" style="z-index: 25; max-width: 500px;">
                <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                    <span class="material-icons" style="font-size: 2rem; color: var(--vi-danger, #b91c1c);">campaign</span>
                    <div style="flex: 1; min-width: 0;">
                        <div style="text-transform: uppercase; font-weight: bold;">Signalement</div>
                        <div id="report_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                            Chargement…
                        </div>
                    </div>
                </div>
                <div id="report_content" style="padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
                    <div style="display: flex; justify-content: center; padding: 0.5rem;">
                        <img src="/pub/bars.svg" alt="Chargement" style="height: 1.5rem;">
                    </div>
                </div>
            </div>
        `;

        this.load();
    }

    async load() {
        try {
            const response = await fetch(
                `/segment_panel/id/${this.reportId}`,
                { credentials: "same-origin" }
            );
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            const data = await response.json();
            this.render(data);
        } catch (error) {
            console.error("Erreur en chargeant le signalement :", error);
            const subtitle = this.querySelector("#report_subtitle");
            if (subtitle) subtitle.textContent = "";
            const content = this.querySelector("#report_content");
            if (content) {
                content.innerHTML = html`<div style="font-size: small; color: var(--vi-text-muted, #6b7280);">Impossible de charger le signalement.</div>`;
            }
        }
    }

    render(data) {
        const street = data.name || data.segment_name || "";
        const subtitle = this.querySelector("#report_subtitle");
        const content = this.querySelector("#report_content");

        if (subtitle) {
            subtitle.textContent = "Conversation";
        }

        const photos = normalizePhotos(data);
        const comment = data.comment && data.comment.trim() !== ""
            ? escapeHtml(data.comment)
            : "Aucun commentaire.";
        const author = data.user_name || "Anonyme";
        const created_at = data.created_at || "";
        const timeago = data.timeago || "";
        const enabled = data.enabled !== false && data.enabled !== "false";
        const replies = Array.isArray(data.replies) ? data.replies : [];
        const conversation = replies.map(reply => renderReply(reply, 1)).join("");

        content.innerHTML = html`
            <div style="padding: 0.5rem; ${enabled ? "" : "opacity: 0.5;"}">
                <div style="display: flex; margin: 0.25rem 0; cursor: default;">
                    <div style="align-content: start; width: 100%;">
                        <div style="display: flex; flex-direction: row; justify-content: space-between;">
                            <div style="display: flex;">
                                <div style="font-size: small;">${escapeHtml(created_at)}</div>
                                <div style="font-size: small; margin-left: 0.25rem;">(${escapeHtml(author)})</div>
                            </div>
                            <div style="font-size: small; margin-right: 0.5rem;">${escapeHtml(timeago)}</div>
                        </div>
                        <div style="font-weight: bold; font-size: small;">${escapeHtml(street)}</div>
                        <div style="display: flex; flex-direction: row; align-items: center; justify-content: space-between;">
                            <div style="display: flex; flex-direction: column; gap: 0.25rem; min-width: 0;">
                                <div style="font-size: small; color: var(--vi-text, #4b5563);">${comment}</div>
                                <div id="report_photos" style="display: none;"></div>
                            </div>
                            <div style="display: flex; flex-direction: row; align-items: center;">
                                <md-icon-button id="toggle_button" style="--md-icon-button-icon-size: 1.25rem;" title="${enabled ? "Masquer de la carte" : "Afficher sur la carte"}" aria-label="${enabled ? "Masquer de la carte" : "Afficher sur la carte"}">
                                    <span class="material-icons" style="font-size: 1.25rem;">${enabled ? "visibility_off" : "visibility"}</span>
                                </md-icon-button>
                                <md-icon-button id="reply_button" style="margin-left: 0.5rem; --md-icon-button-icon-size: 1.25rem;">
                                    <span class="material-icons" style="font-size: 1.25rem;">reply</span>
                                </md-icon-button>
                            </div>
                        </div>
                    </div>
                </div>
                <hr style="border: none; border-bottom: 1px solid var(--vi-border, #e5e7eb); margin: 0.5rem 0;">
            </div>

            ${replies.length > 0 ? html`
                <div style="padding: 0 0.5rem 0.5rem;">${conversation}</div>
            ` : ""}

            <div style="display: flex; justify-content: center; padding: 0 0.5rem 0.5rem;">
                <md-filled-button id="close_button">fermer</md-filled-button>
            </div>
        `;

        const photosContainer = content.querySelector("#report_photos");
        if (photos.length > 0) {
            photosContainer.style.display = "block";
            const gallery = document.createElement("vi-photo-gallery");
            gallery.photos = photos;
            photosContainer.appendChild(gallery);
        }

        content.querySelectorAll(".report-reply-button").forEach(button => {
            button.addEventListener("click", async (event) => {
                event.stopPropagation();
                const parentCommentId = button.dataset.replyId;
                const viMain = getViMain();
                this.remove();
                if (!document.querySelector("#info_panel_up")) {
                    await viMain.infoPanelUp();
                }
                await showReplyForm(String(this.reportId), parentCommentId);
            });
        });

        content.querySelector("#close_button").addEventListener("click", () => {
            this.remove();
        });

        content.querySelector("#reply_button").addEventListener("click", async () => {
            const viMain = getViMain();
            this.remove();
            if (!document.querySelector("#info_panel_up")) {
                await viMain.infoPanelUp();
            }
            await showReplyForm(String(this.reportId), null);
        });

        content.querySelector("#toggle_button").addEventListener("click", async () => {
            const button = content.querySelector("#toggle_button");
            button.disabled = true;
            try {
                const response = await fetch(`/report/toggle/${this.reportId}`, {
                    method: "POST",
                    credentials: "same-origin"
                });
                const result = await response.json();
                if (!result.success) {
                    alert("Erreur: " + (result.error || "Erreur inconnue"));
                    button.disabled = false;
                    return;
                }

                // Forcer le rechargement des tuiles de signalements.
                const map = getViMain().map;
                const reportSource = map.getSource("report");
                if (reportSource) {
                    reportSource.setUrl(`${window.location.origin}/report?t=${Date.now()}`);
                }
                this.load();
            } catch (error) {
                console.error("Erreur en modifiant le signalement :", error);
                button.disabled = false;
            }
        });
    }
}

customElements.define("vi-report-panel", ReportPanel);
