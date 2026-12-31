import { getViMain } from '/custom-elements/vi-context.js';
import ViInfo from './vi-info.js';

let html = String.raw;

// Libellés et couleurs des états renvoyés par la vue snow_removal_status.
const STATUSES = {
    in_progress: { label: "En cours", color: "var(--vi-pink, #be185d)", icon: "🚜" },
    planned: { label: "Planifié", color: "var(--vi-pink-strong, #9d174d)", icon: "📅" },
    completed: { label: "Terminé", color: "var(--vi-success, #16a34a)", icon: "✅" },
    not_planned: { label: "Aucune opération planifiée", color: "var(--vi-info, #0891b2)", icon: "ℹ️" },
    no_info: { label: "Aucune information", color: "var(--vi-text-muted, #6b7280)", icon: "❔" },
    other: { label: "Autre information", color: "var(--vi-text-muted, #6b7280)", icon: "ℹ️" }
};

const QUEBEC_SNOW_URL = "https://www.ville.quebec.qc.ca/citoyens/deneigement/info-deneigement.aspx";

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function capitalizeFirst(value) {
    const text = String(value ?? "");
    return text.length === 0 ? text : text[0].toUpperCase() + text.slice(1);
}

function detailsKey(details) {
    if (!details) return "";
    return [
        details.street || "",
        details.between || "",
        ...(details.sides || []).map(side => [side.side || "", side.status || "", side.schedule || ""].join("~"))
    ].join("|");
}

function placeFor(group) {
    return group.name || group.details?.street || group.street || "";
}

// Regroupe les objets qui partagent le même état et le même emplacement pour
// n'afficher qu'une carte par tronçon logique.
function groupSegments(segments) {
    const groups = new Map();
    for (const segment of segments || []) {
        const key = [
            segment.city,
            segment.kind,
            segment.status,
            segment.street || "",
            segment.name || "",
            segment.detail || "",
            detailsKey(segment.details)
        ].join("|");
        let group = groups.get(key);
        if (!group) {
            group = { ...segment, ids: [] };
            groups.set(key, group);
        }
        group.ids.push(`${segment.city}:${segment.kind}:${segment.snow_id}`);
    }
    return [...groups.values()];
}

function statusFor(group) {
    if (group.kind === "light" || group.kind === "light_street") {
        if (group.status === "in_progress") {
            return { label: "Feu clignotant allumé", color: "var(--vi-pink, #be185d)", icon: "🚜" };
        }
        if (group.status === "planned") {
            return { label: "Feu clignotant programmé", color: "var(--vi-orange, #f97316)", icon: "📅" };
        }
        if (group.status === "not_planned") {
            return { label: "Feu clignotant éteint", color: "var(--vi-success, #16a34a)", icon: "❄️" };
        }
        if (group.status === "other") {
            return { label: "Feu clignotant hors service", color: "var(--vi-text-muted, #6b7280)", icon: "⚠️" };
        }
    }
    if (group.kind === "operation") {
        return {
            ...STATUSES[group.status] || STATUSES.other,
            label: group.raw_status ? `Déneigement — ${group.raw_status}` : "Déneigement en cours"
        };
    }
    return STATUSES[group.status] || STATUSES.other;
}

function labelFor(group) {
    return statusFor(group).label;
}

function sourceFor(group) {
    if (group.city === "quebec") {
        return html`
            <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">
                Source : Ville de Québec — Info-Déneigement (CC BY 4.0)
            </div>
            <a href="${QUEBEC_SNOW_URL}" target="_blank" rel="noopener noreferrer"
               style="display: inline-block; margin-top: 0.375rem; color: var(--vi-link, #1a73e8);">
                Voir la carte Info-Déneigement
            </a>
        `;
    }

    const infoneigeUrl = `https://www.infoneige.ca/vdm/polylineInfo.php?u=&id=${encodeURIComponent(group.snow_id)}&w=${window.innerWidth}`;
    return html`
        <div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">
            Source : Info Neige (infoneige.ca) — Ville de Montréal (CC BY 4.0)
        </div>
        <a href="${infoneigeUrl}" target="_blank" rel="noopener noreferrer"
           style="display: inline-block; margin-top: 0.375rem; color: var(--vi-link, #1a73e8);">
            Voir les détails sur Info Neige
        </a>
    `;
}

export default class SnowRemovalPanel extends HTMLElement {
    constructor(ids, coords = null) {
        super();
        this.ids = ids || [];
        this.coords = coords;
    }

    connectedCallback() {
        this.innerHTML = html`
            <div id="snow_removal_panel" class="vi-panel">
                <div style="display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem; border-bottom: 1px solid var(--vi-border, #e5e7eb);">
                    <img src="/pub/snow.png" alt="" style="width: 2rem; height: 2rem; flex-shrink: 0;">
                    <div style="flex: 1; min-width: 0;">
                        <div style="text-transform: uppercase; font-weight: bold;">Déneigement</div>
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
                <div id="snow_removal_snow" style="display: none; margin: 0 0.75rem 0.75rem; padding: 0.5rem 0.6rem; border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; background: var(--vi-surface-alt, rgba(148, 163, 184, 0.1));"></div>
                <div style="display: flex; justify-content: center; padding: 0 0.75rem 0.75rem;">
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
        this.loadSnow();
    }

    async loadSnow() {
        if (!this.coords) return;
        const { lng, lat } = this.coords;
        if (!Number.isFinite(lng) || !Number.isFinite(lat)) return;

        try {
            const response = await fetch(`/point_panel_lng_lat/${lng}/${lat}`, {
                credentials: "same-origin"
            });
            if (!response.ok) return;
            const data = await response.json();
            if (!this.isConnected) return;
            this.renderSnow(data.snow);
        } catch (error) {
            console.error("Erreur en chargeant la neige au sol :", error);
        }
    }

    renderSnow(snow) {
        const snowElement = this.querySelector("#snow_removal_snow");
        if (!snowElement) return;

        if (snow && snow.quantity) {
            snowElement.style.display = "block";
            snowElement.innerHTML = html`
                <div style="display: flex; align-items: center; gap: 0.35rem; font-size: small; font-weight: bold; line-height: 1.25;">
                    <span style="flex-shrink: 0;">❄️</span>
                    <span>Neige au sol : ${escapeHtml(snow.quantity)}</span>
                </div>
                <div style="display: flex; flex-direction: column; gap: 0.125rem; margin-top: 0.25rem; font-size: small; line-height: 1.25;">
                    <div><span style="color: var(--vi-text-muted, #6b7280);">Mesure :</span> ${escapeHtml(snow.measured_at)}</div>
                    <div><span style="color: var(--vi-text-muted, #6b7280);">Source :</span> ${escapeHtml(snow.source)}</div>
                </div>
            `;
        } else {
            snowElement.style.display = "none";
            snowElement.innerHTML = "";
        }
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
            console.error("Erreur en chargeant les détails du déneigement :", error);
            this.showError("Impossible de charger les détails du déneigement.");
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

        const places = [...new Set(groups.map(placeFor).filter(Boolean))];
        subtitle.textContent = places.length === 0
            ? "Tronçon de rue"
            : places.length === 1
                ? places[0]
                : `${places.length} emplacements concernés`;

        content.innerHTML = groups.map(group => {
            const status = statusFor(group);
            const label = labelFor(group);
            const place = escapeHtml(placeFor(group) || "Emplacement non précisé");
            const between = group.details?.between
                ? html`<div style="margin-top: 0.125rem; color: var(--vi-text-muted, #6b7280);">${escapeHtml(capitalizeFirst(group.details.between))}</div>`
                : "";
            const sides = group.details?.sides?.length
                ? html`
                    <div style="display: flex; flex-direction: column; gap: 0.375rem; margin-top: 0.5rem;">
                        ${group.details.sides.map(side => html`
                            <div style="padding-top: 0.375rem; border-top: 1px dashed var(--vi-border, #e5e7eb);">
                                <div style="font-weight: 600;">${escapeHtml(capitalizeFirst(side.side))}</div>
                                <div>${escapeHtml(side.status)}${side.schedule ? html` — ${escapeHtml(capitalizeFirst(side.schedule))}` : ""}</div>
                            </div>
                        `).join("")}
                    </div>
                `
                : "";
            const nearby = (group.kind === "light" || group.kind === "operation")
                && group.street
                && group.street !== group.name
                ? html`<div style="margin-top: 0.125rem;">📍 À proximité de ${escapeHtml(group.street)}</div>`
                : "";
            const parking = group.detail
                ? html`<div style="margin-top: 0.125rem;">Stationnement : ${escapeHtml(group.detail)}</div>`
                : "";

            return html`
                <div style="border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; padding: 0.625rem;">
                    <div style="display: flex; align-items: center; gap: 0.5rem;">
                        <span style="font-size: 1.1rem; line-height: 1;">${status.icon}</span>
                        <div style="font-weight: bold; color: ${status.color}; flex: 1;">
                            ${escapeHtml(label)}
                        </div>
                    </div>
                    <div style="margin-top: 0.375rem; font-size: small;">
                        <div>📍 ${place}</div>
                        ${between}
                        ${sides}
                        ${nearby}
                        ${parking}
                        ${sourceFor(group)}
                    </div>
                </div>
            `;
        }).join("");
    }
}

customElements.define("vi-snow-removal-panel", SnowRemovalPanel);
