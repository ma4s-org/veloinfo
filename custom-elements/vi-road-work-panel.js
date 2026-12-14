import { getViMain } from '/custom-elements/vi-context.js';
import ViInfo from './vi-info.js';

let html = String.raw;

// Libellés et couleurs des impacts connus.
const IMPACTS = {
    bike_path: { label: "Piste cyclable touchée", color: "#b91c1c", icon: "🚲" },
    blocked: { label: "Rue fermée", color: "#b91c1c", icon: "⛔" },
    traffic: { label: "Circulation touchée", color: "#c2410c", icon: "⚠️" },
    parking: { label: "Stationnement touché", color: "#4b5563", icon: "🅿️" },
    sidewalk: { label: "Trottoir touché", color: "#4b5563", icon: "🚶" },
    other: { label: "Autre impact", color: "#4b5563", icon: "ℹ️" },
    unknown: { label: "Impact non précisé", color: "#4b5563", icon: "❓" }
};

const KINDS = {
    zone: "Zone",
    segment: "Tronçon",
    point: "Entrave ponctuelle"
};

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function formatDate(value) {
    if (!value) return null;
    const parts = value.split("-").map(Number);
    if (parts.length !== 3 || parts.some(Number.isNaN)) return value;
    const [year, month, day] = parts;
    return new Date(year, month - 1, day).toLocaleDateString("fr-CA", {
        day: "numeric",
        month: "long",
        year: "numeric"
    });
}

function dateRange(start, end) {
    const startLabel = formatDate(start);
    const endLabel = formatDate(end);
    if (startLabel && endLabel) return `Du ${startLabel} au ${endLabel}`;
    if (startLabel) return `À partir du ${startLabel}`;
    if (endLabel) return `Jusqu'au ${endLabel}`;
    return "Dates non précisées";
}

// Regroupe les tronçons qui décrivent le même travail pour n'afficher qu'une
// carte par source, impact et période.
function groupWorks(works) {
    const groups = new Map();
    for (const work of works || []) {
        const key = [work.source, work.start_date, work.end_date, work.impact, work.kind].join("|");
        let group = groups.get(key);
        if (!group) {
            group = { ...work, streets: [] };
            groups.set(key, group);
        }
        if (work.street && !group.streets.includes(work.street)) {
            group.streets.push(work.street);
        }
    }
    return [...groups.values()];
}

export default class RoadWorkPanel extends HTMLElement {
    constructor(ids) {
        super();
        this.ids = ids || [];
    }

    connectedCallback() {
        this.innerHTML = html`
            <div id="road_work_panel" class="vi-panel">
                <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                    <img src="/pub/road-work.png" alt="" style="width: 2rem; height: 2rem; flex-shrink: 0;">
                    <div style="flex: 1; min-width: 0;">
                        <div style="text-transform: uppercase; font-weight: bold;">Travaux</div>
                        <div id="road_work_subtitle" style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                            Chargement…
                        </div>
                    </div>
                </div>
                <div id="road_work_content" style="padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem;">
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
            this.showError("Aucun travail identifié à cet endroit.");
            return;
        }

        try {
            const params = new URLSearchParams({ ids: this.ids.join(",") });
            const response = await fetch(
                `/road_work_details?${params}`,
                { credentials: "same-origin" }
            );
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            const data = await response.json();
            this.render(data.works || []);
        } catch (e) {
            console.error("Erreur en chargeant les travaux :", e);
            this.showError("Impossible de charger les détails des travaux.");
        }
    }

    showError(message) {
        const subtitle = this.querySelector("#road_work_subtitle");
        if (subtitle) subtitle.textContent = "";
        const content = this.querySelector("#road_work_content");
        if (content) {
            content.innerHTML = html`<div style="font-size: small; color: var(--vi-text-muted, #6b7280);">${escapeHtml(message)}</div>`;
        }
    }

    render(works) {
        const groups = groupWorks(works);
        const subtitle = this.querySelector("#road_work_subtitle");
        const content = this.querySelector("#road_work_content");

        if (!groups.length) {
            subtitle.textContent = "";
            content.innerHTML = html`
                <div style="font-size: small; color: var(--vi-text-muted, #6b7280);">
                    Aucun détail disponible à cet endroit.
                </div>
            `;
            return;
        }

        const allStreets = [...new Set(groups.flatMap(group => group.streets))];
        subtitle.textContent = allStreets.length === 0
            ? "Zone de travaux"
            : allStreets.length === 1
                ? allStreets[0]
                : `${allStreets.length} rues concernées`;

        content.innerHTML = groups.map(group => {
            const impact = IMPACTS[group.impact] || IMPACTS.unknown;
            const kind = KINDS[group.kind] || KINDS.zone;
            const streets = group.streets.length
                ? group.streets.map(escapeHtml).join(", ")
                : "Rue non précisée";

            return html`
                <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem;">
                    <div style="display: flex; align-items: center; gap: 0.5rem;">
                        <span style="font-size: 1.1rem; line-height: 1;">${impact.icon}</span>
                        <div style="font-weight: bold; color: ${impact.color}; flex: 1;">
                            ${impact.label}
                        </div>
                        <div style="font-size: x-small; text-transform: uppercase; color: var(--vi-text-muted, #6b7280);">
                            ${kind}
                        </div>
                    </div>
                    <div style="margin-top: 0.375rem; font-size: small;">
                        <div>📍 ${streets}</div>
                        <div style="margin-top: 0.125rem;">📅 ${dateRange(group.start_date, group.end_date)}</div>
                        <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">
                            Source : ${escapeHtml(group.source_name)}
                        </div>
                    </div>
                </div>
            `;
        }).join("");
    }
}

customElements.define("vi-road-work-panel", RoadWorkPanel);
