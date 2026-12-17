import ViPhotoScroll from "./vi-photo-scroll.js";
import { getViMain } from '/custom-elements/vi-context.js';
import ViInfo from "./vi-info.js";
import { showReplyForm } from '/custom-elements/vi-reply-form.js';
import ReportPanel from "./vi-report-panel.js";
let html = String.raw;

class SegmentPanel extends HTMLElement {
    constructor(data) {
        super();
        this.data = data;
    }

    connectedCallback() {
        // Initialiser le panneau avec les données
        if (this.data) {
            this.render(this.data);
        }
    }
    
    // Mettre à jour le segment avec une nouvelle géométrie
    updateSegment(newData) {
        // Mettre à jour les données
        if (newData.geom_json) {
            this.data.geom_json = newData.geom_json;
            // Mettre à jour l'input caché geom_json dans le formulaire
            const geomInput = this.querySelector('input[name="geom_json"]');
            if (geomInput) {
                geomInput.value = newData.geom_json;
            }
        }
    }

    render(data) {
        let photo_ids = data.photo_ids;
        let html = String.raw;
        let photos = '';

        let inner = html`
            <form>
                ${data.is_reporting ? html`
                <div style="background: #fef3c7; border: 1px solid #fcd34d; border-radius: 0.375rem; padding: 0.5rem; margin-bottom: 0.5rem; font-size: small; color: #92400e;">
                    Cliquez sur la carte pour étendre en ligne, puis enregistrez.
                </div>` : ''}
                <input type="hidden" name="way_ids" value="${data.way_ids}">
                <input type="hidden" name="geom_json" value='${data.geom_json || ""}'>
                <input type="text" name="user_name" style="border: 2px solid; border-color: var(--vi-border, #80808099);" placeholder="Nom" value="${data.user_name}">
                <textarea rows="4" cols="50" name="comment" style="border: 2px solid; border-color: var(--vi-border, #80808099);" placeholder="Commentaire"></textarea>
                <div style="margin: 0.5rem; display: flex; align-items: center;">
                    <span class="material-icons" id="photo_icon" style="font-size: 1.5rem; cursor: pointer;">add_a_photo</span>
                    <span id="photo_label" style="font-size: small; color: var(--vi-text-muted, #6b7280); margin-left: 0.5rem;">Choisissez une photo</span>
                </div>
                <input type="file" id="photo" name="photo" accept="image/*" style="display: none;">
                <md-dialog id="photo_source_dialog">
                    <div slot="headline">Ajouter une photo</div>
                    <div slot="actions" style="display: flex; gap: 8px; justify-content: center;">
                        <md-filled-button id="photo_source_camera">📷 Appareil photo</md-filled-button>
                        <md-filled-button id="photo_source_file">📁 Fichier</md-filled-button>
                    </div>
                </md-dialog>
                <div style="display: flex; justify-content: center;">
                    <md-filled-button id="save" type="button">Enregistrer</md-filled-button>
                    <md-filled-button id="cancel" type="button">annuler</md-filled-button>
                </div>
            </form>
        `;

        let innerHTML = html`
            <div id="segment_panel" style="position: absolute; width: 100%; max-height: 50%; overflow: auto; max-width: 500px; background-color: var(--vi-surface,white); z-index: 20; bottom: 0; border-radius: 0.5rem;">
                <img id="spinner" style="z-index: 30; bottom: 2rem; margin-left: auto; margin-right: auto; left: 0; right: 0; display: none;" src="/pub/bars.svg" />
                <div  style="padding: 0.5rem; margin: 0.25rem;">
                    ${inner}
                    <div style="display: flex; flex-direction: row; overflow: auto;">
                        ${data.photo_ids.map(photo_id => /*html*/`
                            <img id="${photo_id}" class="photo-thumbnail" style="height: 6rem; cursor: pointer;"
                                    src="/images/${photo_id}_thumbnail.jpeg" alt="photo">
                        `).join('')}
                    </div>
                    <div id="photo_scroll"></div>
                </div>
            </div>
        `;
        this.innerHTML = innerHTML;

        let that = this;

        this.querySelectorAll('.photo-thumbnail').forEach(img => {
            img.addEventListener('click', async (event) => {
                let photo_id = event.target.id;
                let response = await fetch(`/photo_scroll/${photo_id}/${data.way_ids}`);
                let photoScrollData = await response.json();
                let photoScroll = new ViPhotoScroll(photoScrollData);
                document.querySelector('#photo_scroll_inner')?.remove();
                this.querySelector('#photo_scroll').innerHTML = '';
                this.querySelector('#photo_scroll').appendChild(photoScroll);
            });
        });

        this.querySelector('#save')?.addEventListener('click', async (event) => {
            that.querySelector('#save').disabled = true;
            // clear the cache first
            const cacheNames = await caches.keys();
            Promise.all(
                cacheNames.map(name => caches.delete(name))
            );
            await fetch('/segment_panel', {
                method: 'POST',
                body: new FormData(this.querySelector('form'))
            });
            event.preventDefault();
            // Nettoyer la géométrie locale de la carte (layers et sources "selected")
            const viMain = getViMain();
            const map = viMain.map;
            if (map.getLayer("selected")) map.removeLayer("selected");
            if (map.getLayer("selected-outline")) map.removeLayer("selected-outline");
            if (map.getSource("selected")) map.removeSource("selected");
            // Nettoyer les marqueurs
            if (viMain.start_marker) { viMain.start_marker.remove(); viMain.start_marker = null; }
            if (viMain.end_marker) { viMain.end_marker.remove(); viMain.end_marker = null; }
            viMain._segmentStart = null;
            viMain._firstClick = null;
            // Forcer le rechargement des tuiles report pour afficher le nouveau report
            const reportSource = map.getSource('report');
            if (reportSource) {
                reportSource.setUrl(`${window.location.origin}/report?t=${Date.now()}`);
            }
            // Après un nouveau report, basculer vers le panel de contributions
            viMain.infoPanelUp();
        });
        this.querySelector('#cancel')?.addEventListener('click', async (event) => {
            getViMain().clear();
            event.preventDefault();
        });

        // Bouton photo : menu de choix entre caméra et fichier sur mobile
        // Firefox propose nativement le choix caméra/fichiers avec accept="image/*" seul,
        // les autres navigateurs (Chrome, Safari) nécessitent un dialogue personnalisé.
        const photoIcon = this.querySelector('#photo_icon');
        const photoDialog = this.querySelector('#photo_source_dialog');
        const photoInput = this.querySelector('#photo');
        const isMobile = /android|iphone|ipad|ipod/i.test(navigator.userAgent);
        const isFirefox = /firefox/i.test(navigator.userAgent);
        const needDialog = isMobile && !isFirefox;

        const updatePhotoLabel = (e) => {
            const file = e.target.files?.[0];
            const label = this.querySelector('#photo_label');
            if (label && file) label.textContent = file.name;
        };
        photoInput?.addEventListener('change', updatePhotoLabel);

        if (needDialog && photoDialog) {
            // Chrome / Safari mobile : dialogue avec choix caméra / fichier
            photoIcon?.addEventListener('click', () => photoDialog.show());
            this.querySelector('#photo_source_camera')?.addEventListener('click', () => {
                photoDialog.close();
                photoInput.setAttribute('capture', 'environment');
                photoInput.click();
            });
            this.querySelector('#photo_source_file')?.addEventListener('click', () => {
                photoDialog.close();
                photoInput.removeAttribute('capture');
                photoInput.click();
            });
        } else {
            // Firefox mobile / desktop : input direct sans capture
            // (Firefox propose nativement caméra + fichiers avec accept="image/*")
            photoIcon?.addEventListener('click', () => photoInput.click());
        }

        let map = getViMain().map;
        
        // Si geom_json est vide, on ne peut pas parser
        if (!data.geom_json || data.geom_json.trim() === "") {
            console.warn("SegmentPanel: geom_json est vide, affichage sans géométrie");
            return;
        }
        
        var geom = JSON.parse(data.geom_json);

        // Déterminer le type de géométrie et l'adapter
        let geomType = "MultiLineString";
        let geomCoords = geom;
        
        // Si le geom est déjà un objet GeoJSON complet (Polygon, MultiPolygon, etc.)
        if (geom.type && geom.coordinates) {
            geomType = geom.type;
            geomCoords = geom.coordinates;
        }

        if (data.fit_bounds) {
            // Adapter fitBounds selon le type de géométrie
            let coordsToUse = geomCoords;
            // Pour MultiPolygon: [[[[x,y],...],...],...], on prend le premier polygon's outer ring
            if (geomType === "MultiPolygon" && Array.isArray(geomCoords[0])) {
                coordsToUse = geomCoords[0][0];
            }
            // Pour Polygon: [[[x,y],...],...], on prend le outer ring (premier élément)
            if (geomType === "Polygon" && Array.isArray(geomCoords[0])) {
                coordsToUse = geomCoords[0];
            }
            // Pour LineString: [[lng,lat], [lng,lat], ...] - déjà dans le bon format
            if (geomType === "LineString") {
                coordsToUse = geomCoords;
            }
            // Pour MultiLineString: [[[lng,lat],...],...], on prend le premier linestring
            if (geomType === "MultiLineString" && Array.isArray(geomCoords[0])) {
                coordsToUse = geomCoords[0];
            }
            // Pour Polygon dans le cas de report (géométrie fermée), on utilise tous les points
            if (geomType === "Polygon") {
                coordsToUse = geomCoords[0];
            }
            
            // Calculer les bounds à partir des coordonnées
            const bounds = coordsToUse.reduce(
                (bounds, coord) => {
                    return [
                        [Math.min(coord[0], bounds[0][0]), Math.min(coord[1], bounds[0][1])],
                        [Math.max(coord[0], bounds[1][0]), Math.max(coord[1], bounds[1][1])]
                    ];
                },
                [[Infinity, Infinity], [-Infinity, -Infinity]]
            );
            map.fitBounds(bounds, { padding: window.innerHeight * .12 });
        }
        const viMain = getViMain();
        if (!data.edit) {
            // Nettoyer les couches existantes (selected et selected-outline)
            if (map.getLayer("selected")) {
                map.removeLayer("selected");
            }
            if (map.getLayer("selected-outline")) {
                map.removeLayer("selected-outline");
            }
            if (map.getSource("selected")) {
                map.removeSource("selected");
            }
            
            // Créer la nouvelle source
            map.addSource("selected", {
                "type": "geojson",
                "data": {
                    "type": "Feature",
                    "properties": {},
                    "geometry": {
                        "type": geomType,
                        "coordinates": geomCoords
                    }
                }
            });
            
            // Choisir le type de layer selon la géométrie
            if (geomType === "Polygon" || geomType === "MultiPolygon") {
                // Layer de remplissage pour les polygones
                map.addLayer({
                    "id": "selected",
                    "type": "fill",
                    "source": "selected",
                    "paint": {
                        "fill-color": "#0000ff",
                        "fill-opacity": 0.3,
                        "fill-antialias": true
                    }
                }, "Road labels");
                
                // Ajouter aussi un contour pour mieux voir les bords
                map.addLayer({
                    "id": "selected-outline",
                    "type": "line",
                    "source": "selected",
                    "paint": {
                        "line-width": 2,
                        "line-color": "#0000ff",
                        "line-opacity": 0.8
                    }
                }, "Road labels");
            } else {
                // Layer de ligne pour LineString/MultiLineString
                map.addLayer({
                    "id": "selected",
                    "type": "line",
                    "source": "selected",
                    "paint": {
                        "line-width": 50,
                        "line-color": "hsl(205, 100%, 50%)",
                        "line-blur": 0,
                        "line-opacity": 0.50
                    }
                }, "Road labels");
            }
        }
    }
}
export default SegmentPanel;
customElements.define('vi-segment-panel', SegmentPanel);

class InfopanelContribution extends HTMLElement {
    constructor() {
        super();
    }

    connectedCallback() {
        const comment_id = this.getAttribute('comment-id');
        const report_id = this.getAttribute('report_id');
        const created_at = this.getAttribute('created_at');
        const timeago = this.getAttribute('timeago');
        const name = this.getAttribute('name');
        const photo_path_thumbnail = this.getAttribute('photo_path_thumbnail');

        const enabled = this.getAttribute('enabled') !== 'false';
        const user_name = this.getAttribute('user_name');
        const comment = this.getAttribute('comment');
        this.innerHTML = html`
            <div id="contribution_${report_id}" style="display: flex; margin: 0.25rem 0; cursor: pointer; ${enabled ? '' : 'opacity: 0.5;'}">
                <div style="align-content: start; width: 100%;">
                    <div style="display: flex; flex-direction: row; justify-content: space-between;">
                        <div style="display: flex;">
                            <div style="font-size: small;">${created_at}</div>
                            <div style="font-size: small; margin-left: 0.25rem;">(${user_name})</div>
                        </div>
                        <div style="font-size: small; margin-right: 0.5rem;">${timeago}</div>
                    </div>
                    <div style="font-weight: bold; font-size: small;">${name}</div>
                    <div style="display: flex; flex-direction: row; align-items: center; justify-content: space-between;">
                        <div style="display: flex; flex-direction: row; align-items: center;">
                            ${photo_path_thumbnail && photo_path_thumbnail !== "null" ? `<img style="width: 2rem; height: 2rem; margin: 0 0.5rem; border-radius: 0.125rem;" src="${photo_path_thumbnail}" alt="photo">` : ''}
                            <div style="font-size: small; color: var(--vi-text, #4b5563);">${comment}</div>
                        </div>
                        <div style="display: flex; flex-direction: row; align-items: center;">
                            <md-icon-button id="toggle_${report_id}" style="--md-icon-button-icon-size: 1.25rem;" title="${enabled ? 'Masquer de la carte' : 'Afficher sur la carte'}" aria-label="${enabled ? 'Masquer de la carte' : 'Afficher sur la carte'}">
                                <span class="material-icons" style="font-size: 1.25rem;">${enabled ? 'visibility_off' : 'visibility'}</span>
                            </md-icon-button>
                            <md-icon-button id="reply_${report_id}_${comment_id || ''}" style="margin-left: 0.5rem; --md-icon-button-icon-size: 1.25rem;">
                                <span class="material-icons" style="font-size: 1.25rem;">reply</span>
                            </md-icon-button>
                        </div>
                    </div>
                </div>
            </div>
            <hr style="border: none; border-bottom: 1px solid var(--vi-border, #e5e7eb); margin: 0.5rem 0;">
        `;

        // Le bouton Reply a pour ID "reply_{report_id}_{comment_id}" ou "reply_{report_id}" si pas de comment_id
        const replyBtn = this.querySelector(`[id^="reply_${report_id}"]`);
        replyBtn?.addEventListener('click', async (e) => {
            e.stopPropagation();
            const parts = replyBtn.id.replace('reply_', '').split('_');
            const report_id = parts[0];
            const comment_id = parts[1] || null;
            const parentCommentId = comment_id ? parseInt(comment_id) : null;
            await showReplyForm(report_id, parentCommentId);
        });

        // Bouton toggle (effacer/réactiver le report)
        const toggleBtn = this.querySelector(`#toggle_${report_id}`);
        toggleBtn?.addEventListener('click', async (e) => {
            e.stopPropagation();
            const response = await fetch(`/report/toggle/${report_id}`, { method: 'POST', credentials: 'same-origin' });
            const result = await response.json();
            if (result.success) {
                // Forcer le rechargement des tuiles report sur la carte
                const map = getViMain().map;
                const reportSource = map.getSource('report');
                if (reportSource) {
                    reportSource.setUrl(`${window.location.origin}/report?t=${Date.now()}`);
                }

                // Recharger les contributions
                let bounds = map.getBounds();
                let r = await fetch(`/info_panel/up/${bounds._sw.lng}/${bounds._sw.lat}/${bounds._ne.lng}/${bounds._ne.lat}`);
                let json = await r.json();
                let viInfo = document.querySelector('vi-info');
                if (viInfo) viInfo.data = json;
            } else {
                alert('Erreur: ' + (result.error || 'Erreur inconnue'));
            }
        });

        // Zoomer sur le geom de la contribution au clic (sauf sur les boutons)
        this.addEventListener('click', async (e) => {
            if (e.target.closest('md-icon-button')) return;

            // Ouvrir le panneau de détail du signalement par-dessus la liste.
            const info = getViMain().querySelector('#info');
            info.appendChild(new ReportPanel(report_id));

            const r = await fetch(`/segment_panel/id/${report_id}`, { credentials: 'same-origin' });
            const data = await r.json();
            if (!data.geom_json || data.geom_json.trim() === "") return;
            const geom = JSON.parse(data.geom_json);
            const map = getViMain().map;

            // geom_json peut être soit un objet GeoJSON ({type, coordinates}) soit un tableau brut Vec<Vec<[f64;2]>>
            let coordsToUse;
            if (geom.type && geom.coordinates) {
                if (geom.type === "Polygon") {
                    coordsToUse = geom.coordinates[0];
                } else if (geom.type === "MultiPolygon") {
                    coordsToUse = geom.coordinates[0][0];
                } else if (geom.type === "LineString") {
                    coordsToUse = geom.coordinates;
                } else if (geom.type === "MultiLineString") {
                    coordsToUse = geom.coordinates[0];
                } else {
                    coordsToUse = geom.coordinates;
                }
            } else {
                // Format brut Vec<Vec<[f64;2]>> — le premier élément est l'anneau extérieur
                coordsToUse = Array.isArray(geom[0]) && Array.isArray(geom[0][0]) ? geom[0] : geom;
            }

            const bounds = coordsToUse.reduce(
                ([min, max], coord) => [
                    [Math.min(coord[0], min[0]), Math.min(coord[1], min[1])],
                    [Math.max(coord[0], max[0]), Math.max(coord[1], max[1])],
                ],
                [[Infinity, Infinity], [-Infinity, -Infinity]]
            );
            map.fitBounds(bounds, { padding: window.innerHeight * .12 });
        });
    }
}

customElements.define('infopanel-contribution', InfopanelContribution);
