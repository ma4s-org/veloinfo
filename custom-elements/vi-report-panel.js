import { getViMain } from '/custom-elements/vi-context.js';
import { showReplyForm } from '/custom-elements/vi-reply-form.js';

let html = String.raw;

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function photoUrl(value) {
    if (!value || value === "null") return null;
    return value.startsWith("/") ? value : `/images/${value}`;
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
            subtitle.textContent = street || "Contribution citoyenne";
        }

        const photo = photoUrl(data.photo_path_thumbnail);
        const comment = data.comment && data.comment.trim() !== ""
            ? escapeHtml(data.comment)
            : "Aucun commentaire.";
        const author = data.user_name || "Anonyme";
        const date = [data.created_at, data.timeago].filter(Boolean).join(" · ");
        const enabled = data.enabled !== false && data.enabled !== "false";

        content.innerHTML = html`
            <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem; display: flex; flex-direction: column; gap: 0.5rem;">
                ${!enabled ? html`<div style="font-size: x-small; text-transform: uppercase; color: var(--vi-text-muted, #6b7280);">Masqué de la carte</div>` : ""}

                <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                    ${escapeHtml(author)}${date ? ` · ${escapeHtml(date)}` : ""}
                </div>

                <div style="font-size: small;">${comment}</div>

                ${photo ? html`<img src="${photo}" alt="Photo du signalement" style="max-width: 100%; max-height: 12rem; border-radius: 0.25rem; object-fit: contain; align-self: flex-start;">` : ""}
            </div>

            <div style="display: flex; justify-content: center; gap: 0.5rem;">
                <md-outlined-button id="reply_button">
                    <span slot="icon" class="material-icons" style="font-size: 1.25rem;">reply</span>
                    répondre
                </md-outlined-button>
                <md-outlined-button id="toggle_button">
                    <span slot="icon" class="material-icons" style="font-size: 1.25rem;">${enabled ? "visibility_off" : "visibility"}</span>
                    ${enabled ? "masquer" : "afficher"}
                </md-outlined-button>
            </div>

            <div style="display: flex; justify-content: center;">
                <md-filled-button id="close_button">fermer</md-filled-button>
            </div>
        `;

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
