import { getViMain } from '/custom-elements/vi-context.js';
import ViInfo from './vi-info.js';

let html = String.raw;

// Libellés et couleurs des états renvoyés par la vue snow_removal_status.
const STATUSES = {
    in_progress: { label: "Chargement en cours", color: "#be185d", icon: "🚜" },
    planned: { label: "Chargement planifié", color: "#9d174d", icon: "📅" },
    completed: { label: "Chargement terminé", color: "#16a34a", icon: "✅" },
    not_planned: { label: "Aucun chargement planifié", color: "#0891b2", icon: "ℹ️" },
    no_info: { label: "Aucune information", color: "#6b7280", icon: "❔" },
    other: { label: "Autre information", color: "#6b7280", icon: "ℹ️" }
};

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

// Regroupe les tronçons qui partagent le même état et la même rue pour
// n'afficher qu'une carte par tronçon logique.
function groupSegments(segments) {
    const groups = new Map();
    for (const segment of segments || []) {
        const key = [segment.status, segment.street || ""].join("|");
        let group = groups.get(key);
        if (!group) {
            group = { ...segment, ids: [] };
            groups.set(key, group);
        }
        group.ids.push(segment.snow_id);
    }
    return [...groups.values()];
}

export default class SnowRemovalPanel extends HTMLElement {
    constructor(ids) {
        super();
        this.ids = ids || [];
    }

    connectedCallback() {
        this.innerHTML = html`
            <div id="snow_removal_panel" class="vi-panel">
                <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                    <img src="/pub/snow.png" alt="" style="width: 2rem; height: 2rem; flex-shrink: 0;">
                    <div style="flex: 1; min-width: 0;">
                        <div style="text-transform: uppercase; font-weight: bold;">Chargement de la neige</div>
                        <div id="snow_removal_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                            Chargement…
                        </div>
                    </div>
                </div>
                <div id="snow_removal_content" style="padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
                    <div style="display: flex; justify-content: center; padding: 0.5rem;">
                        <img src="/pub/bars.svg" alt="Chargement" style="height: 1.5rem;">
                    </div>
                </div>
                <div style="display: flex; justify-content: flex-end; padding: 0 0.75rem 0.75rem;">
                    <md-filled-button id="close_button">fermer</md-filled-button>
                </div>
            </div>
        `;

        this.querySelector("#close_button").addEventListener("click", () => {
            const viMain = getViMain();
            const info = viMain.querySelector("#info");
            info.innerHTML = "";
            info.appendChild(new ViInfo(null));
        });

        this.load();
    }

    async load() {
        if (this.ids.length === 0) {
            this.showError("Aucun tronçon identifié à cet endroit.");
            return;
        }

        try {
            const params = new URLSearchParams({ ids: this.ids.join(",") });
            const response = await fetch(
                `/snow_removal_details?${params}`,
                { credentials: "same-origin" }
            );
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            const data = await response.json();
            this.render(data.segments || []);
        } catch (error) {
            console.error("Erreur en chargeant le chargement de la neige :", error);
            this.showError("Impossible de charger les détails du chargement de la neige.");
        }
    }

    showError(message) {
        const subtitle = this.querySelector("#snow_removal_subtitle");
        if (subtitle) subtitle.textContent = "";
        const content = this.querySelector("#snow_removal_content");
        if (content) {
            content.innerHTML = html`<div style="font-size: small; color: var(--vi-text-muted, #6b7280);">${escapeHtml(message)}</div>`;
        }
    }

    render(segments) {
        const groups = groupSegments(segments);
        const subtitle = this.querySelector("#snow_removal_subtitle");
        const content = this.querySelector("#snow_removal_content");

        if (!groups.length) {
            subtitle.textContent = "";
            content.innerHTML = html`
                <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                    Aucun détail disponible à cet endroit.
                </div>
            `;
            return;
        }

        const allStreets = [...new Set(groups.map(group => group.street).filter(Boolean))];
        subtitle.textContent = allStreets.length === 0
            ? "Tronçon de rue"
            : allStreets.length === 1
                ? allStreets[0]
                : `${allStreets.length} rues concernées`;

        content.innerHTML = groups.map(group => {
            const status = STATUSES[group.status] || STATUSES.other;
            const street = group.street ? escapeHtml(group.street) : "Rue non précisée";
            const infoneigeUrl = `https://www.infoneige.ca/vdm/polylineInfo.php?u=&id=${encodeURIComponent(group.ids[0])}&w=${window.innerWidth}`;

            return html`
                <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem;">
                    <div style="display: flex; align-items: center; gap: 0.5rem;">
                        <span style="font-size: 1.1rem; line-height: 1;">${status.icon}</span>
                        <div style="font-weight: bold; color: ${status.color}; flex: 1;">
                            ${status.label}
                        </div>
                    </div>
                    <div style="margin-top: 0.375rem; font-size: small;">
                        <div>📍 ${street}</div>
                        <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">
                            Source : Info Neige (infoneige.ca) — Ville de Montréal (CC BY 4.0)
                        </div>
                        <a href="${infoneigeUrl}" target="_blank" rel="noopener noreferrer"
                           style="display: inline-block; margin-top: 0.375rem;">
                            Voir les détails sur Info Neige
                        </a>
                    </div>
                </div>
            `;
        }).join("");
    }
}

customElements.define("vi-snow-removal-panel", SnowRemovalPanel);
