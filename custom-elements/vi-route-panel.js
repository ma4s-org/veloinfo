import { getViMain } from '/custom-elements/vi-context.js';
import { replaceState } from '/custom-elements/vi-install-utils.js';
let html = String.raw;

class RoutePanel extends HTMLElement {
    constructor() {
        super();
    }

    connectedCallback() {
        const coordinatesAttr = this.getAttribute('coordinates');
        let coordinates;
        try {
            coordinates = coordinatesAttr ? JSON.parse(coordinatesAttr) : null;
        } catch (e) {
            console.error('RoutePanel: invalid coordinates JSON:', coordinatesAttr, e);
            return;
        }
        const ferry = this.getAttribute("ferry");
        const hasFerry = ferry === "true";
        // Les noms de routes sont transmis via l'attribut HTML "names"
        // Le JSON est HTML-encodé côté serveur (&quot; etc.), le navigateur
        // décode automatiquement lors de getAttribute()
        const viMain = getViMain();
        const namesAttr = this.getAttribute('names');
        try {
            this.routeNames = namesAttr ? JSON.parse(namesAttr) : null;
        } catch (e) {
            console.error('RoutePanel: invalid names JSON:', namesAttr, e);
            this.routeNames = null;
        }
        if (!coordinates || !coordinates[0]) {
            console.error("RoutePanel: coordinates not found");
            return;
        }

        const safeCoordinates = coordinates[0];
        const fastCoordinates = coordinates[1] || null; // Peut être undefined si une seule route
        let map = viMain.map;

        // La route commence et se termine sur la route la plus proche des
        // points choisis (le serveur y projette le départ et l'arrivée).
        const startCoord = safeCoordinates[0];
        const endCoord = safeCoordinates[safeCoordinates.length - 1];

        // Créer le marqueur de destination (bleu) à la fin de la route si pas
        // déjà présent. S'il existe, on le laisse au point choisi par
        // l'utilisateur : la route s'arrête au bord de la rue la plus proche.
        if (!viMain.end_marker) {
            viMain.end_marker = new maplibregl.Marker({ color: "#00f" })
                .setLngLat([endCoord[0], endCoord[1]])
                .addTo(map);
        }

        // Mettre à jour le marqueur de départ (rouge) au début de la route
        if (viMain.start_marker) {
            viMain.start_marker.setLngLat([startCoord[0], startCoord[1]]);
            viMain.start_marker.getElement().style.filter = ''; // Reset color if needed
            viMain.start_marker.remove();
            viMain.start_marker = new maplibregl.Marker({ color: "#f00" }).setLngLat([startCoord[0], startCoord[1]]).addTo(map);
        }

        // Mettre à jour l'URL avec les coordonnées de la route
        const url = new URL(window.location);
        url.searchParams.set('start_lng', startCoord[0].toFixed(6));
        url.searchParams.set('start_lat', startCoord[1].toFixed(6));
        url.searchParams.set('end_lng', endCoord[0].toFixed(6));
        url.searchParams.set('end_lat', endCoord[1].toFixed(6));
        replaceState(url);
        if (map.getLayer("selected_safe")) {
            map.getSource("selected_safe").setData({
                "type": "Feature",
                "properties": {},
                "geometry": {
                    "type": "MultiLineString",
                    "coordinates": [safeCoordinates]
                }
            });
        } else {
            map.addSource("selected_safe", {
                "type": "geojson",
                "data": {
                    "type": "Feature",
                    "properties": {},
                    "geometry": {
                        "type": "MultiLineString",
                        "coordinates": [safeCoordinates]
                    }
                }
            })
            map.addLayer({
                "id": "selected_safe",
                "type": "line",
                "source": "selected_safe",
                "paint": {
                    "line-width": 7,
                    "line-color": "hsl(205, 100%, 50%)",
                    "line-blur": 0,
                    "line-opacity": 0.85
                }
            },
                "Road labels")
        }

        // Afficher la route rapide uniquement si elle existe
        if (fastCoordinates) {
            if (map.getLayer("selected_fast")) {
                map.getSource("selected_fast").setData({
                    "type": "Feature",
                    "properties": {},
                    "geometry": {
                        "type": "MultiLineString",
                        "coordinates": [fastCoordinates]
                    }
                });
            } else {
                map.addSource("selected_fast", {
                    "type": "geojson",
                    "data": {
                        "type": "Feature",
                        "properties": {},
                        "geometry": {
                            "type": "MultiLineString",
                            "coordinates": [fastCoordinates]
                        }
                    }
                })
                map.addLayer({
                    "id": "selected_fast",
                    "type": "line",
                    "source": "selected_fast",
                    "paint": {
                        "line-width": 8,
                        "line-color": "hsla(310, 100%, 50%, 1.00)",
                        "line-blur": 0,
                        "line-opacity": 0.50
                    }
                },
                    "Road labels")
            }
        } else {
            // Nettoyer la route rapide si elle n'existe pas
            if (map.getLayer("selected_fast")) {
                map.removeLayer("selected_fast");
            }
            if (map.getSource("selected_fast")) {
                map.removeSource("selected_fast");
            }
        }

        viMain.clearDistanceCache();
        let totalDistanceSafe = viMain.calculateTotalDistance(safeCoordinates).toFixed(1);
        viMain.clearDistanceCache();
        let totalDistanceFast = fastCoordinates ? viMain.calculateTotalDistance(fastCoordinates).toFixed(1) : null;
        if (viMain.usageRouteId) {
            window.viUsage?.routeUpdate?.('result', {
                routeId: viMain.usageRouteId,
                safeDistanceKm: Number.parseFloat(totalDistanceSafe),
                fastDistanceKm: totalDistanceFast ? Number.parseFloat(totalDistanceFast) : null,
            });
        }
        let totalDurationSafe = totalDistanceSafe / 15.0
        let totalDurationFast = totalDistanceFast ? totalDistanceFast / 15.0 : null;
        let durationStringSafe = "";
        let hours = Math.floor(totalDurationSafe);
        let minutes = Math.round((totalDurationSafe - hours) * 60.0)
        if (hours >= 1.0) {
            durationStringSafe = hours + " heures et "
        }
        durationStringSafe += ` ${minutes} minutes à 15 km/h`
        let durationStringFast = "";
        if (totalDurationFast) {
            hours = Math.floor(totalDurationFast);
            minutes = Math.round((totalDurationFast - hours) * 60.0)
            if (hours >= 1.0) {
                durationStringFast = hours + " heures et "
            }
            durationStringFast += ` ${minutes} minutes à 15 km/h`
        }

        // Construire le bouton rapide seulement s'il existe une route rapide
        const errorText = this.getAttribute('error') ? this.getAttribute('error') : '';
        const avoidFerryBtn = hasFerry ? html`
            <md-outlined-button id="avoid-ferry-btn" style="position: absolute; right: -1em; transform: scale(0.75); transform-origin: left center; --md-sys-color-primary: var(--vi-text, #666666);">éviter traversier</md-outlined-button>
        ` : '';
        const fastRouteButton = fastCoordinates ? html`
            <md-filled-button id="fast-route-btn"style="--md-sys-color-primary: #ffcbfcff">
                <div style="font-weight: bold;">
                    Itinéraire rapide
                </div>
                <div style="font-size: 0.9em;">
                    Longueur: <span style="font-weight: bold; font-size: 1.3em;">${totalDistanceFast}</span> kms
                </div>
                ${errorText}
            </md-filled-button>
        ` : '';

        let innerHTML = html`
            <div class="vi-panel"
                style="display: flex; justify-content: center; flex-direction: column">
                <div style="display: flex; flex-direction: row; justify-content: center; gap: 1em; padding: 1em;">
                    <md-filled-button id="safe-route-btn" style="--md-sys-color-primary: #c8dff5ff">
                        <div style="font-weight: bold;">
                            Itinéraire sécurisé
                        </div>
                        <div style="font-size: 0.9em;">
                            Longueur: <span style="font-weight: bold; font-size: 1.3em;">${totalDistanceSafe}</span> kms
                        </div>
                        ${errorText}
                    </md-filled-button>
                    ${fastRouteButton}
                </div>
                <div style="display: flex; flex-direction: row; justify-content: center; gap: 0.5em; padding-bottom: 1em; position: relative;">
                    <md-outlined-button id="change-start-btn" style="position: absolute; left: 1em; transform: scale(0.75); transform-origin: left center; --md-sys-color-primary: var(--vi-text, #666666);">changer départ</md-outlined-button>
                    <md-filled-button id="cancel-btn">annuler</md-filled-button>
                    ${avoidFerryBtn}
                </div>
                <div style="display: flex; flex-direction: row; justify-content: center; gap: 1em; padding-bottom: 1em;">
                </div>
            </div>
        `;
        this.innerHTML = innerHTML;

        this.querySelector('#safe-route-btn').addEventListener('click', () => {
            if (viMain.usageRouteId) {
                window.viUsage?.routeUpdate?.('follow', {
                    routeId: viMain.usageRouteId,
                    chosenRoute: 'safe',
                    remainingKm: Number.parseFloat(totalDistanceSafe),
                });
            }
            const panel = document.createElement('vi-follow-panel');
            panel.setAttribute('route', 'safe');
            panel.setAttribute('usage_route_id', viMain.usageRouteId || '');
            panel.setAttribute('usage_route_type', 'safe');
            panel.setAttribute('coordinates', JSON.stringify(coordinates));
            panel.setAttribute('route_names', JSON.stringify(this.routeNames));
            document.getElementById("info").textContent = '';
            document.getElementById("info").appendChild(panel);
        });
        if (this.querySelector('#fast-route-btn')) {
            this.querySelector('#fast-route-btn').addEventListener('click', () => {
                if (viMain.usageRouteId) {
                    window.viUsage?.routeUpdate?.('follow', {
                        routeId: viMain.usageRouteId,
                        chosenRoute: 'fast',
                        remainingKm: Number.parseFloat(totalDistanceFast),
                    });
                }
                const panel = document.createElement('vi-follow-panel');
                panel.setAttribute('route', 'fast');
                panel.setAttribute('usage_route_id', viMain.usageRouteId || '');
                panel.setAttribute('usage_route_type', 'fast');
                panel.setAttribute('coordinates', JSON.stringify(coordinates));
                panel.routeNames = this.routeNames;
                document.getElementById("info").textContent = '';
                document.getElementById("info").appendChild(panel);
            });
        }
        this.querySelector('#change-start-btn').addEventListener('click', () => {
            // Extraire la destination de la dernière coordonnée de la route sécurisée
            const safeCoordinates = coordinates[0];
            const destination = { lng: safeCoordinates[safeCoordinates.length - 1][0], lat: safeCoordinates[safeCoordinates.length - 1][1] };
            // Stocker la destination dans vi-main
            viMain.changeStartDestination = destination;
            let innerHTML = '<vi-change-start></vi-change-start>'
            document.getElementById("info").innerHTML = innerHTML;
        });
        if (this.querySelector('#avoid-ferry-btn')) {
            this.querySelector('#avoid-ferry-btn').addEventListener('click', async () => {
                // Remplacer par vi-route-searching avec les coordonnées de départ et d'arrivée
                const safeCoordinates = coordinates[0];
                const start = { lng: safeCoordinates[0][0], lat: safeCoordinates[0][1] };
                const end = { lng: safeCoordinates[safeCoordinates.length - 1][0], lat: safeCoordinates[safeCoordinates.length - 1][1] };
                
                // Attendre que le custom element soit défini
                if (!customElements.get('vi-route-searching')) {
                    await customElements.whenDefined('vi-route-searching');
                }
                
                const newPanel = document.createElement('vi-route-searching');
                newPanel.setAttribute('start-lng', start.lng);
                newPanel.setAttribute('start-lat', start.lat);
                newPanel.setAttribute('end-lng', end.lng);
                newPanel.setAttribute('end-lat', end.lat);
                newPanel.setAttribute('allow-ferry', 'false');
                const infoContainer = document.getElementById('info');
                infoContainer.textContent = '';
                infoContainer.appendChild(newPanel);
            });
        }
        this.querySelector('#cancel-btn').addEventListener('click', () => {
            viMain.clear();
        });

        var bounds = viMain.fitBounds(safeCoordinates);
        map.fitBounds(bounds, { pitch: 0, padding: window.innerHeight * .12, duration: 900 });
    }
}

customElements.define('vi-route-panel', RoutePanel);
