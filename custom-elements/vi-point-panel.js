import { getViMain } from '/custom-elements/vi-context.js';
import RoadWorkPanel from '/custom-elements/vi-road-work-panel.js';
let html = String.raw;

function escapeHtml(value) {
    return String(value ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function safeUrl(url) {
    if (typeof url !== "string") return null;
    const trimmed = url.trim();
    return /^(https?:\/\/|tel:|mailto:)/i.test(trimmed) ? trimmed : null;
}

function truncate(text, maxLength = 50) {
    const value = String(text ?? "");
    if (value.length <= maxLength) return value;
    const available = maxLength - 1;
    const head = Math.ceil(available / 2);
    const tail = Math.floor(available / 2);
    return `${value.slice(0, head)}…${value.slice(-tail)}`;
}

class PointPanel extends HTMLElement {
    constructor(name, coords, way_ids = null, on_cycleway = false, roadWorkIds = null, pointData = null) {
        super();
        this.name = name;
        this.coords = coords;
        this.way_ids = way_ids;
        this.on_cycleway = on_cycleway;
        this.roadWorkIds = roadWorkIds || [];
        this.pointData = pointData;
    }

    connectedCallback() {
        let innerHTML = html`
            <div id="point_panel" class="vi-panel">
                <div id="point_header" style="display: none; padding: 0.5rem 0.75rem 0.25rem;">
                    <div id="point_name" style="font-size: small; font-weight: bold; line-height: 1.25;"></div>
                    <div id="point_category" style="display: none; font-size: small; line-height: 1.25; color: var(--vi-text-muted, #6b7280);"></div>
                </div>
                <div id="point_details" style="display: flex; flex-direction: column; gap: 0.125rem; padding: 0 0.75rem;"></div>
                <div id="snow_details" style="display: none; margin: 0.5rem 0.75rem 0; padding: 0.5rem 0.6rem; border: 1px solid var(--vi-border, #e5e7eb); border-radius: 0.5rem; background: var(--vi-surface-alt, rgba(148, 163, 184, 0.1));"></div>
                <div id="road_work_slot"></div>

                <div style="display: flex; flex-direction: row; justify-content: center; margin-top: 0.5rem;">
                    <md-filled-button id="route_button" >
                    <img slot="icon" src="/pub/directions.png" style="width: 1rem; height: 1rem; margin-right: 0.25rem;">itinéraire</md-filled-button>
                    <md-filled-button id="report_button">
                    <span slot="icon" style="font-size: 1rem; margin-right: 0.25rem;">⚠️</span>signaler</md-filled-button>
                </div>
                <div style="display: flex; flex-direction: row; justify-content: center; margin-top: 0.5rem;">
                    <md-filled-button id="cancel_button">annuler</md-filled-button>
                </div>
            </div>
        `;
        this.innerHTML = innerHTML;

        if (this.roadWorkIds.length > 0) {
            this.querySelector("#road_work_slot").appendChild(new RoadWorkPanel(this.roadWorkIds));
        }

        if (this.pointData) {
            this.renderPointData(this.pointData);
        } else if (this.coords) {
            this.loadPointData();
        } else if (this.name) {
            this.renderPointData({ name: this.name, details: [] });
        }

        this.querySelector("#route_button").addEventListener("click", () => {
            const viMain = getViMain();
            // Si end_marker n'existe pas, on le crée depuis les coordonnées du panel
            if (!viMain.end_marker && this.coords) {
                viMain.end_marker = new maplibregl.Marker({ color: "#00f" })
                    .setLngLat([this.coords.lng, this.coords.lat])
                    .addTo(viMain.map);
            }
            viMain.route();
        });

        if (this.querySelector("#report_button")) {
            this.querySelector("#report_button").addEventListener("click", async () => {
                const viMain = getViMain();

                // Supprimer le point_panel avant de passer en mode signalement
                const pointPanel = document.getElementById("point_panel");
                if (pointPanel) {
                    pointPanel.parentElement.innerHTML = "";
                }

                // Nettoyer les anciens markers
                if (viMain.start_marker) {
                    viMain.start_marker.remove();
                    viMain.start_marker = null;
                }
                if (viMain.end_marker) {
                    viMain.end_marker.remove();
                    viMain.end_marker = null;
                }

                // Supprimer seulement les layers/sources de sélection
                ["selected", "selected-outline"].forEach(layer => {
                    if (viMain.map.getLayer(layer)) viMain.map.removeLayer(layer);
                });
                ["selected", "selected-outline"].forEach(source => {
                    if (viMain.map.getSource(source)) viMain.map.removeSource(source);
                });

                // Activer le mode "signaler"
                viMain._isReporting = true;

                // Sauvegarder le point de départ
                const lng = this.coords.lng;
                const lat = this.coords.lat;
                viMain._reportingSegment = { startLng: lng, startLat: lat };

                // Simuler un double-clic au MÊME endroit
                viMain._firstClick = { lng, lat };

                // Créer un événement factice pour le 2ème clic (au même endroit)
                const fakeEvent = {
                    lngLat: { lng, lat }
                };

                // Appeler select() qui va détecter _firstClick et créer le cercle + segment_panel
                await viMain.select(fakeEvent);
            });
        }

        this.querySelector("#cancel_button").addEventListener("click", () => {
            getViMain().clear();
        });
    }

    async loadPointData() {
        try {
            const response = await fetch(`/point_panel_lng_lat/${this.coords.lng}/${this.coords.lat}`);
            if (!response.ok) return;
            const data = await response.json();
            if (!this.isConnected) return;
            this.renderPointData(data);
        } catch (e) {
            console.error("Erreur en chargeant les données du point :", e);
        }
    }

    renderPointData(data) {
        if (!data) return;
        this.pointData = data;
        this.name = data.name || this.name || "";

        const header = this.querySelector("#point_header");
        const nameElement = this.querySelector("#point_name");
        const categoryElement = this.querySelector("#point_category");
        const detailsElement = this.querySelector("#point_details");

        if (nameElement) nameElement.textContent = this.name;
        if (categoryElement) {
            if (data.category) {
                categoryElement.textContent = data.category;
                categoryElement.style.display = "block";
            } else {
                categoryElement.textContent = "";
                categoryElement.style.display = "none";
            }
        }
        if (header) {
            header.style.display = (this.name || data.category) ? "block" : "none";
        }

        if (detailsElement) {
            const details = Array.isArray(data.details) ? data.details : [];
            detailsElement.innerHTML = details.map(detail => {
                const url = safeUrl(detail.url);
                const isWebUrl = url && /^https?:/i.test(url);
                const displayValue = isWebUrl ? truncate(detail.value) : String(detail.value ?? "");
                const value = escapeHtml(displayValue);
                const renderedValue = url
                    ? `<a href="${escapeHtml(url)}"${isWebUrl ? ` target="_blank" rel="noopener noreferrer" title="${escapeHtml(url)}"` : ''} style="color: inherit; text-decoration: underline;">${value}</a>`
                    : value;
                return html`<div style="display: flex; align-items: baseline; gap: 0.35rem; font-size: small; line-height: 1.25;"><span style="flex-shrink: 0;">${escapeHtml(detail.icon || "")}</span><div style="min-width: 0;"><span style="color: var(--vi-text-muted, #6b7280);">${escapeHtml(detail.label)} :</span> <span style="white-space: pre-line;">${renderedValue}</span></div></div>`;
            }).join("");
        }

        const snowElement = this.querySelector("#snow_details");
        if (snowElement) {
            const snow = data.snow;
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
                        <div><span style="color: var(--vi-text-muted, #6b7280);">Distance de la maille :</span> ${escapeHtml(snow.distance)}</div>
                    </div>
                `;
            } else {
                snowElement.style.display = "none";
                snowElement.innerHTML = "";
            }
        }
    }
}

export default PointPanel;

customElements.define('vi-point-panel', PointPanel);
