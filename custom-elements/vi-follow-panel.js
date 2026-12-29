import { getViMain } from '/custom-elements/vi-context.js';

class FollowPanel extends HTMLElement {
    constructor() {
        super();
        // Only safe initializations allowed in constructor (no DOM/attribute access)
        this.routeCoordinates = null;
        // Utilisation d'une variable privée pour supporter le getter/setter
        this._routeNames = null;
        // Track the last returned coordinate index
        this.lastPassedVertex = null;
        // Track the last announced turn to avoid repetition
        this.lastSpokenTurnIndex = -1;
        this.spokenTurnIndices = new Set();
    }

    set routeNames(value) {
        let route = this.getAttribute('route');
        if (this.isConnected && value) {
            // Tableau 2D initial ([ [safe], [fast] ]) ou 1D (recalcul WebSocket)
            if (Array.isArray(value) && Array.isArray(value[0])) {
                this._routeNames = (route === "safe") ? (value[0] || []) : (value[1] || []);
            } else {
                this._routeNames = value || [];
            }
        } else {
            // Stocké temporairement en attendant l'exécution de connectedCallback
            this._routeNames = value;
        }
    }

    get routeNames() {
        return this._routeNames || [];
    }

    connectedCallback() {
        // Solution 1 : Déclaré localement ici pour éviter l'erreur 2451 (conflit de scope)
        const html = String.raw;

        // Read attributes and set up state now that the element is connected
        let map = getViMain().map;
        let coordinates = JSON.parse(this.getAttribute('coordinates'));
        let route = this.getAttribute('route');
        let routeIndex = route === "safe" ? 0 : 1;
        let otherId = route === "safe" ? "selected_fast" : "selected_safe";
        let rawNamesAttr = this.getAttribute('route_names');
        let names = rawNamesAttr ? JSON.parse(rawNamesAttr) : null;

        this.routeCoordinates = coordinates[routeIndex];
        this.usageRouteId = this.getAttribute('usage_route_id') || null;
        this.usageRouteType = this.getAttribute('usage_route_type') || null;
        this.usageCompleted = false;
        this.lastUsageProgressAt = 0;
        this.lastUsageProgress = 0;
        this.lastUsageRemaining = null;
        this._usagePageHide = () => this.sendUsageAbandon();
        window.addEventListener('pagehide', this._usagePageHide);
        if (rawNamesAttr) {
            this.routeNames = names;
        } else if (this._routeNames) {
            // Pré-assigné par propriété avant connexion (tableau 2D non traité)
            this._routeNames = (Array.isArray(this._routeNames) && Array.isArray(this._routeNames[0]))
                ? (this._routeNames[routeIndex] || [])
                : (this._routeNames || []);
        }
        if (map.getLayer(otherId)) {
            map.removeLayer(otherId);
        }
        if (map.getSource(otherId)) {
            map.removeSource(otherId);
        }

        let totalDistance = getViMain().calculateTotalDistance(this.routeCoordinates, 0).toFixed(1);
        let innerHTML = html`
            <div class="vi-panel">
                <div id="follow" style="display: flex; flex-direction: column; justify-content: center;">
                    <div id="next_street" style="display: flex; flex-direction: row; align-items: baseline; justify-content: center; padding: 0.5em 1em; min-height: 2em; font-size: 1.05em; font-weight: bold; color: var(--vi-link, #1a73e8); line-height: 1.4; text-align: center;">
                    </div>
                    <div style="display: flex;justify-content: center;">
                        <div>
                            distance à faire :
                        </div>
                        <div id="total_distance" style="margin-left: 2em; font-size: 1.2em; font-weight: bold;">
                            ${totalDistance} kms
                        </div>
                    </div>
                    <div style="display: flex;justify-content: center;">
                        <button id="cancel-follow-btn" type="button" style="background-color: rgb(94 234 212); color: rgb(19 105 89); border: none; border-radius: 9999px; padding: 0.5em 1.5em; font-size: 1em; font-weight: bold; text-transform: uppercase; cursor: pointer; -webkit-tap-highlight-color: transparent;">annuler</button>
                    </div>
                </div>
            </div>
        `;
        this.innerHTML = innerHTML;
        this.querySelector('#cancel-follow-btn').addEventListener('click', () => {
            getViMain().clear();
        });

        this.intervalId = setInterval(async () => {
            if (!document.body.contains(this)) {
                clearInterval(this.intervalId);
                return;
            }
            this.updatePosition();
        }, 5_000);
        this.updatePosition();

        // Bloquer le recentrage automatique pendant 10 s quand l'utilisateur déplace la carte
        this.userPannedAt = 0;
        this._panHandler = () => {
            this.userPannedAt = Date.now();
        };
        map.on('dragstart', this._panHandler);

        let soundButton = document.getElementById('sound_button');
        if (soundButton) {
            soundButton.style.display = 'flex';
        }
    }

    disconnectedCallback() {
        if (getViMain().isGeolocateActive) {
            getViMain().geolocate.trigger();
        }
        clearInterval(this.intervalId);
        let map = getViMain().map;
        if (this._panHandler) {
            map.off('dragstart', this._panHandler);
        }
        if (this._usagePageHide) {
            window.removeEventListener('pagehide', this._usagePageHide);
        }
        this.sendUsageAbandon();
        let soundButton = document.getElementById('sound_button');
        if (soundButton) {
            soundButton.style.display = 'none';
        }
    }

    sendUsageAbandon() {
        if (!this.usageRouteId || this.usageCompleted) {
            return;
        }
        window.viUsage?.routeUpdate?.('abandon', {
            routeId: this.usageRouteId,
            progress: this.lastUsageProgress,
            remainingKm: this.lastUsageRemaining,
        });
        // Évite un second envoi si pagehide puis disconnected se succèdent.
        this.usageCompleted = true;
    }

    updatePosition() {
        if (this.updating) {
            return;
        }
        navigator.geolocation.getCurrentPosition(async (position) => {
            getViMain().updatePositionState(position);

            let lastPassedVertexIndex = this.findLastPassedVertex(
                position.coords.longitude,
                position.coords.latitude,
                this.routeCoordinates
            );
            let { distance: distanceToRoute, bestIndex } = this.distanceToRoute(
                position.coords.longitude,
                position.coords.latitude,
                this.routeCoordinates,
                lastPassedVertexIndex
            );

            // Si un segment en avant du lastPassedVertex est significativement
            // plus proche (cas où findLastPassedVertex est en retard d'un
            // vertex à cause du bruit GPS), on avance l'index pour rester
            // cohérent avec la position réelle.
            if (bestIndex !== null && bestIndex > lastPassedVertexIndex) {
                lastPassedVertexIndex = bestIndex;
                this.lastPassedVertex = bestIndex;
            }

            if (distanceToRoute > 0.05) { // 50 meters
                // Garde-fou avant recalcul : la fenêtre étroite (back=2, forward=2)
                // peut perdre le segment réellement le plus proche (épingle,
                // demi-tour, segments courts, lastPassedVertex en retard). On
                // rescrute avec une fenêtre élargie (back=3, forward=10) pour
                // mesurer la vraie distance à l'itinéraire. Si elle reste sous
                // 50 m, on continue normalement (auto-avance incluse) sans
                // recalcul. Sinon, on recalcule vraiment.
                let wide = this.distanceToRoute(
                    position.coords.longitude,
                    position.coords.latitude,
                    this.routeCoordinates,
                    lastPassedVertexIndex,
                    { back: 3, forward: 10 }
                );
                if (wide.distance <= 0.05) {
                    distanceToRoute = wide.distance;
                    if (wide.bestIndex !== null && wide.bestIndex > lastPassedVertexIndex) {
                        lastPassedVertexIndex = wide.bestIndex;
                        this.lastPassedVertex = wide.bestIndex;
                    }
                } else {
                    // we are too far from the route. We calculate it again.
                    this.updating = true;
                    const socket = new WebSocket(`/recalculate_route/${this.getAttribute('route')}/${position.coords.longitude}/${position.coords.latitude}/${this.routeCoordinates[this.routeCoordinates.length - 1][0]}/${this.routeCoordinates[this.routeCoordinates.length - 1][1]}?allow_ferry=true`);
                    socket.onerror = () => { this.updating = false; };
                    socket.onclose = (event) => {
                        if (event.code !== 1000 && this.updating) {
                            this.updating = false;
                        }
                    };
                    socket.onmessage = async (event) => {
                        let data = JSON.parse(event.data);
                        if (data.coordinates) {
                            socket.close();
                            let sourceId = this.getAttribute('route') === "safe" ? "selected_safe" : "selected_fast";
                            getViMain().map.getSource(sourceId).setData({
                                "type": "Feature",
                                "properties": {},
                                "geometry": {
                                    "type": "MultiLineString",
                                    "coordinates": [data.coordinates]
                                }
                            });
                            this.routeCoordinates = data.coordinates;
                            this.lastPassedVertex = null;
                            this.lastSpokenTurnIndex = -1;
                            this.spokenTurnIndices = new Set();
                            this.routeNames = data.names || [];
                            getViMain().clearDistanceCache();
                            this.updating = false;
                            // Rejoue updatePosition avec la nouvelle route.
                            this.updatePosition();
                            return;
                        } else {
                            // non-coordinate message; ignore
                        }
                    }
                    return;
                }
            }
            let remainingDistance = getViMain().calculateTotalDistance(this.routeCoordinates, lastPassedVertexIndex);
            let totalDistance = remainingDistance.toFixed(1);
            if (document.getElementById('total_distance')) {
                document.getElementById('total_distance').innerText = `${totalDistance} kms`;
            }

            // Suivi analytique : progression le long de l'itinéraire.
            const routeDistance = getViMain().calculateTotalDistance(this.routeCoordinates, 0);
            const progress = routeDistance > 0
                ? Math.min(1, Math.max(0, 1 - remainingDistance / routeDistance))
                : 0;
            this.lastUsageProgress = progress;
            this.lastUsageRemaining = remainingDistance;
            if (this.usageRouteId && !this.usageCompleted) {
                if (remainingDistance <= 0.1
                    || lastPassedVertexIndex >= this.routeCoordinates.length - 2) {
                    this.usageCompleted = true;
                    window.viUsage?.routeUpdate?.('complete', {
                        routeId: this.usageRouteId,
                        progress: 1,
                        remainingKm: 0,
                    });
                } else if (Date.now() - this.lastUsageProgressAt >= 15000) {
                    this.lastUsageProgressAt = Date.now();
                    window.viUsage?.routeUpdate?.('progress', {
                        routeId: this.usageRouteId,
                        progress,
                        remainingKm: remainingDistance,
                    });
                }
            }
            // Position projetée sur le segment courant pour l'affichage et
            // le bearing : évite que la carte pointe vers un côté quand le
            // GPS dérive légèrement hors route.
            let [snappedLng, snappedLat] = this.projectOnRoute(
                position.coords.longitude,
                position.coords.latitude,
                this.routeCoordinates,
                lastPassedVertexIndex
            );
            this.updateNextStreet(lastPassedVertexIndex, snappedLng, snappedLat);
            this.setBearing(this.routeCoordinates, snappedLat, snappedLng, lastPassedVertexIndex);
        });
    }

    updateNextStreet(lastPassedVertexIndex, currentLng, currentLat) {
        let nextStreetEl = document.getElementById('next_street');
        if (!nextStreetEl) {
            return;
        }
        if (!this.routeNames || this.routeNames.length === 0 || !this.routeCoordinates) {
            nextStreetEl.innerText = '';
            return;
        }

        // Sécurité : si routeNames et routeCoordinates n'ont pas la même longueur,
        // on ne peut pas faire confiance aux index pour les virages.
        if (this.routeNames.length > this.routeCoordinates.length) {
            nextStreetEl.innerText = this.routeNames[lastPassedVertexIndex] || 'route inconnue';
            return;
        }

        // names[i] = nom de l'edge i (segment [i, i+1]).
        // Le vertex 0 (raccordement) a souvent name = null, on décale alors
        // au nom du segment suivant. On garde le nom brut (possiblement null)
        // pour la comparaison, le fallback 'route inconnue' ne sert qu'à l'affichage.
        let rawCurrentName = this.routeNames[lastPassedVertexIndex]
            ?? this.routeNames[lastPassedVertexIndex + 1]
            ?? null;
        let currentName = rawCurrentName || 'route inconnue';

        // Trouver le prochain index où le nom change (le "turn index")
        // Un nom null est un changement de rue (ruelle sans nom, chemin, etc.)
        let turnIndex = -1;
        let nextName = null;
        for (let i = lastPassedVertexIndex + 1; i < this.routeNames.length; i++) {
            let name = this.routeNames[i];
            if (name !== rawCurrentName) {
                turnIndex = i;
                nextName = name || 'route inconnue';
                break;
            }
        }

        if (turnIndex === -1) {
            // Pas de virage à venir, on est sur la dernière rue
            nextStreetEl.innerText = currentName;
            return;
        }

        // Calculer la distance jusqu'au point de virage (l'intersection)
        let distanceToTurn = this.calculateDistance(
            currentLat, currentLng,
            this.routeCoordinates[turnIndex - 1][1], this.routeCoordinates[turnIndex - 1][0]
        );

        // N'afficher la prochaine rue que si le virage est à moins de 500 mètres
        if (distanceToTurn <= 0.5) {
            let coords = this.routeCoordinates;
            let turnDirection = this.getTurnDirection(coords, turnIndex);
            let arrow = this.getTurnArrow(turnDirection);
            let distanceMeters = Math.round(distanceToTurn * 1000);
            nextStreetEl.innerHTML = `${currentName} <span style="font-size: 2.5em; line-height: 0; vertical-align: middle;">${arrow}</span> ${nextName} (${distanceMeters} m)`;

            // Collecter et annoncer les virages à moins de 100 m
            if (distanceToTurn <= 0.1) {
                let pendingTurns = [{
                    turnIndex,
                    direction: turnDirection,
                    distanceToTurn,
                    nextName,
                }];
                let searchFromName = this.routeNames[turnIndex];
                for (let i = turnIndex + 1; i < this.routeNames.length; i++) {
                    let name = this.routeNames[i];
                    if (name !== searchFromName) {
                        let dist = this.calculateDistance(
                            currentLat, currentLng,
                            this.routeCoordinates[i - 1][1], this.routeCoordinates[i - 1][0]
                        );
                        if (dist > 0.1) {
                            break;
                        }
                        let dir = this.getTurnDirection(coords, i);
                        let nm = name || 'route inconnue';
                        pendingTurns.push({
                            turnIndex: i,
                            direction: dir,
                            distanceToTurn: dist,
                            nextName: nm,
                        });
                        searchFromName = name;
                    }
                }
                this.announceTurns(pendingTurns);
            }
        } else {
            nextStreetEl.innerText = currentName;
        }
    }

    announceTurns(pendingTurns) {
        // Filtrer les virages déjà annoncés
        let newTurns = pendingTurns.filter(t => !this.spokenTurnIndices.has(t.turnIndex));
        if (newTurns.length === 0) {
            return;
        }
        // Respecter le bouton d'activation du son
        if (!getViMain().soundEnabled) {
            return;
        }
        if (!('speechSynthesis' in window)) {
            return;
        }
        // Marquer tous les virages comme annoncés
        newTurns.forEach(t => this.spokenTurnIndices.add(t.turnIndex));
        this.lastSpokenTurnIndex = newTurns[newTurns.length - 1].turnIndex;

        let phrases = {
            'left': 'Tournez à gauche',
            'right': 'Tournez à droite',
            'straight': 'Continuez tout droit',
            'uturn-left': 'Demi-tour à gauche',
            'uturn-right': 'Demi-tour à droite',
        };

        let parts = newTurns.map(t => {
            let phrase = phrases[t.direction];
            if (!phrase) return null;
            let distanceMeters = Math.round(t.distanceToTurn * 1000);
            return t.nextName && t.nextName !== 'route inconnue'
                ? `${phrase} dans ${distanceMeters} mètres sur ${t.nextName}`
                : `${phrase} dans ${distanceMeters} mètres`;
        }).filter(p => p !== null);

        if (parts.length === 0) {
            return;
        }

        let fullPhrase = parts.join(' et ');
        let utterance = new SpeechSynthesisUtterance(fullPhrase);
        utterance.lang = 'fr-FR';
        speechSynthesis.speak(utterance);
    }

    getTurnDirection(coords, turnIndex) {
        if (!coords || turnIndex < 1 || turnIndex >= coords.length) {
            return 'straight';
        }
        let viMain = getViMain();

        // Bearing avant le virage : calculé sur 2 points en amont
        // (au lieu d'un seul) pour lisser les segments OSM très courts
        // sans risquer de traverser une intersection.
        let lookBack = Math.min(2, turnIndex);
        let bearingBefore = viMain.calculateBearing(
            coords[turnIndex - lookBack][0], coords[turnIndex - lookBack][1],
            coords[turnIndex - 1][0], coords[turnIndex - 1][1]
        );

        // Bearing après le virage : 2 points en aval pour capter
        // la direction réelle de la nouvelle rue.
        let lookForward = Math.min(2, coords.length - turnIndex);
        let bearingAfter = viMain.calculateBearing(
            coords[turnIndex - 1][0], coords[turnIndex - 1][1],
            coords[turnIndex + lookForward - 1][0], coords[turnIndex + lookForward - 1][1]
        );

        // Différence angulaire normalisée entre -180 et +180
        let diff = bearingAfter - bearingBefore;
        if (diff > 180) diff -= 360;
        if (diff < -180) diff += 360;

        // Seuils : |diff| < 30 = tout droit, < -135 = demi-tour gauche,
        // < -30 = gauche, < 135 = droite, sinon demi-tour droite
        if (Math.abs(diff) < 30) {
            return 'straight';
        } else if (diff < -135) {
            return 'uturn-left';
        } else if (diff < -30) {
            return 'left';
        } else if (diff < 135) {
            return 'right';
        } else {
            return 'uturn-right';
        }
    }

    getTurnArrow(direction) {
        switch (direction) {
            case 'left': return '←';
            case 'right': return '→';
            case 'straight': return '↑';
            case 'uturn-left': return '⤺';
            case 'uturn-right': return '⤻';
            default: return '→';
        }
    }

    findLastPassedVertex(longitude, latitude, coordinates) {
        // On suit le dernier vertex de l'itinéraire que l'on a franchi.
        // On n'avance au vertex suivant que lorsqu'on l'a physiquement
        // dépassé : la projection sur le segment courant dépasse la fin
        // (t >= 1), ou on est à moins de 15 m du vertex (bruit GPS).
        // On ne recule jamais : une fois un vertex passé, il l'est pour de bon.
        let currentIndex = this.lastPassedVertex ?? 0;
        while (currentIndex < coordinates.length - 1) {
            let t = this.projectOnSegment(
                longitude, latitude,
                coordinates[currentIndex][0], coordinates[currentIndex][1],
                coordinates[currentIndex + 1][0], coordinates[currentIndex + 1][1]
            );
            let distToNextKm = this.calculateDistance(
                latitude, longitude,
                coordinates[currentIndex + 1][1], coordinates[currentIndex + 1][0]
            );
            if (t >= 1 || distToNextKm < 0.015) {
                currentIndex++;
            } else {
                break;
            }
        }
        this.lastPassedVertex = currentIndex;
        return currentIndex;
    }

    calculateDistance(lat1, lon1, lat2, lon2) {
        const R = 6371; // Earth's radius in km (result is in km)
        const φ1 = lat1 * Math.PI / 180;
        const φ2 = lat2 * Math.PI / 180;
        const Δφ = (lat2 - lat1) * Math.PI / 180;
        const Δλ = (lon2 - lon1) * Math.PI / 180;

        const a = Math.sin(Δφ / 2) * Math.sin(Δφ / 2) +
            Math.cos(φ1) * Math.cos(φ2) *
            Math.sin(Δλ / 2) * Math.sin(Δλ / 2);
        const c = 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));

        const distance = R * c;
        return distance;
    }

    /**
     * Distance à l'itinéraire en scrutant une fenêtre de segments autour de
     * lastPassedVertexIndex. Par défaut la fenêtre est étroite (back=2, forward=2)
     * pour le chemin nominal (snap, bearing). Avant de déclencher un recalcul,
     * on appelle cette fonction avec une fenêtre élargie (back=3, forward=10) pour
     * mesurer la vraie distance à l'itinéraire et éviter les recalculs injustifiés
     * quand le segment réellement le plus proche est hors de la fenêtre étroite
     * (route en épingle, demi-tour, segments courts, lastPassedVertex en retard).
     *
     * On utilise la distance au segment clampée (et non à la droite porteuse),
     * de sorte qu'un utilisateur projeté hors des extrémités du segment soit
     * mesuré au point le plus proche du segment, pas à la droite infinie.
     *
     * Retourne { distance, bestIndex } où bestIndex est l'index du premier
     * vertex du segment le plus proche (peut être > lastPassedVertexIndex si
     * un segment en avant est plus proche — utile pour auto-avancer).
     */
    distanceToRoute(lng, lat, coords, lastPassedVertexIndex, window = { back: 2, forward: 2 }) {
        if (!coords || coords.length === 0) return { distance: Infinity, bestIndex: null };

        let minDistance = Infinity;
        let bestIndex = null;
        let startSeg = Math.max(0, lastPassedVertexIndex - window.back);
        let endSeg = Math.min(coords.length - 2, lastPassedVertexIndex + window.forward);

        for (let i = startSeg; i <= endSeg; i++) {
            let d = this.distanceToSegment(
                lng, lat,
                coords[i][0], coords[i][1],
                coords[i + 1][0], coords[i + 1][1]
            );
            if (d < minDistance) {
                minDistance = d;
                bestIndex = i;
            }
        }

        if (minDistance === Infinity) {
            return { distance: this.calculateDistance(lat, lng, coords[0][1], coords[0][0]), bestIndex: null };
        }

        return { distance: minDistance, bestIndex };
    }

    /**
     * Distance du point (lng, lat) au segment [A, B], avec projection clampée
     * sur le segment (t ∈ [0,1]). Retourne la distance en km.
     */
    distanceToSegment(px, py, ax, ay, bx, by) {
        const latRad = py * Math.PI / 180;
        const cosLat = Math.cos(latRad);
        const kmPerDegLng = 111.32 * cosLat;
        const kmPerDegLat = 110.574;

        let pxk = px * kmPerDegLng;
        let pyk = py * kmPerDegLat;
        let axk = ax * kmPerDegLng;
        let ayk = ay * kmPerDegLat;
        let bxk = bx * kmPerDegLng;
        let byk = by * kmPerDegLat;

        let abx = bxk - axk;
        let aby = byk - ayk;
        let abLenSq = abx * abx + aby * aby;

        if (abLenSq === 0) {
            let dx = pxk - axk;
            let dy = pyk - ayk;
            return Math.sqrt(dx * dx + dy * dy);
        }

        let apx = pxk - axk;
        let apy = pyk - ayk;
        let t = (apx * abx + apy * aby) / abLenSq;
        t = Math.max(0, Math.min(1, t));

        let projx = axk + t * abx;
        let projy = ayk + t * aby;

        let dx = pxk - projx;
        let dy = pyk - projy;
        return Math.sqrt(dx * dx + dy * dy);
    }

    /**
     * Projection clamped du point (lng, lat) sur le segment de l'itinéraire
     * autour de lastPassedVertexIndex. Retourne [lng, lat] projeté en degrés,
     * prêt à être utilisé pour le bearing et l'affichage (snap visuel).
     * Choisit le segment le plus proche parmi les segments voisins (±1) pour
     * rester cohérent avec la position réelle.
     */
    projectOnRoute(lng, lat, coords, lastPassedVertexIndex) {
        if (!coords || coords.length === 0) return [lng, lat];

        let bestSeg = lastPassedVertexIndex;
        let minDist = Infinity;
        let startSeg = Math.max(0, lastPassedVertexIndex - 1);
        let endSeg = Math.min(coords.length - 2, lastPassedVertexIndex + 1);

        for (let i = startSeg; i <= endSeg; i++) {
            let d = this.distanceToSegment(
                lng, lat,
                coords[i][0], coords[i][1],
                coords[i + 1][0], coords[i + 1][1]
            );
            if (d < minDist) {
                minDist = d;
                bestSeg = i;
            }
        }

        let a = coords[bestSeg];
        let b = coords[bestSeg + 1];

        const latRad = lat * Math.PI / 180;
        const cosLat = Math.cos(latRad);
        const kmPerDegLng = 111.32 * cosLat;
        const kmPerDegLat = 110.574;

        let pxk = lng * kmPerDegLng;
        let pyk = lat * kmPerDegLat;
        let axk = a[0] * kmPerDegLng;
        let ayk = a[1] * kmPerDegLat;
        let bxk = b[0] * kmPerDegLng;
        let byk = b[1] * kmPerDegLat;

        let abx = bxk - axk;
        let aby = byk - ayk;
        let abLenSq = abx * abx + aby * aby;

        if (abLenSq === 0) return [a[0], a[1]];

        let apx = pxk - axk;
        let apy = pyk - ayk;
        let t = (apx * abx + apy * aby) / abLenSq;
        t = Math.max(0, Math.min(1, t));

        let projLngK = axk + t * abx;
        let projLatK = ayk + t * aby;

        return [projLngK / kmPerDegLng, projLatK / kmPerDegLat];
    }

    /**
     * Retourne le paramètre t de la projection de (px, py) sur le segment [A, B].
     * t = 0 → point A, t = 1 → point B, t > 0.5 → on a passé le milieu du segment.
     */
    projectOnSegment(px, py, ax, ay, bx, by) {
        const latRad = py * Math.PI / 180;
        const cosLat = Math.cos(latRad);
        const kmPerDegLng = 111.32 * cosLat;
        const kmPerDegLat = 110.574;

        let pxk = px * kmPerDegLng;
        let pyk = py * kmPerDegLat;
        let axk = ax * kmPerDegLng;
        let ayk = ay * kmPerDegLat;
        let bxk = bx * kmPerDegLng;
        let byk = by * kmPerDegLat;

        let abx = bxk - axk;
        let aby = byk - ayk;
        let abLenSq = abx * abx + aby * aby;

        if (abLenSq === 0) return 1; // A et B confondus : considère qu'on a passé A

        let apx = pxk - axk;
        let apy = pyk - ayk;
        let t = (apx * abx + apy * aby) / abLenSq;
        return t;
    }

    setBearing(coordinates, currentLat, currentLng, startIndex) {
        if (!document.body.contains(this)) {
            return;
        }

        // Ne pas recentrer si l'utilisateur a déplacé la carte il y a moins de 10 s
        if (this.userPannedAt && Date.now() - this.userPannedAt < 10_000) {
            return;
        }

        // Find the first coordinate that is at least 50 meters away from current position,
        // en cherchant vers l'avant à partir du point suivant l'index courant.
        // On ignore les vertices qui sont derrière (bearing opposé au vertex suivant)
        // pour éviter que le bearing pointe vers l'arrière après un recalcul.
        let searchStart = startIndex + 1;
        if (searchStart < coordinates.length - 1) {
            let nextBearing = getViMain().calculateBearing(
                currentLng, currentLat,
                coordinates[searchStart][0], coordinates[searchStart][1]
            );
            let followingBearing = getViMain().calculateBearing(
                coordinates[searchStart][0], coordinates[searchStart][1],
                coordinates[searchStart + 1][0], coordinates[searchStart + 1][1]
            );
            let diff = followingBearing - nextBearing;
            if (diff > 180) diff -= 360;
            if (diff < -180) diff += 360;
            // Si le segment suivant va dans la direction opposée (demi-tour),
            // le vertex searchStart est derrière : on l'ignore.
            if (Math.abs(diff) > 135) {
                searchStart = searchStart + 1;
            }
        }

        let hundredMeterAwayIndex = coordinates
            .slice(searchStart)
            .findIndex(coord =>
                this.calculateDistance(
                    currentLat,
                    currentLng,
                    coord[1],
                    coord[0]
                ) >= 0.05 // 50 meters
            );
        
        let targetIndex;
        let useSegmentBearing = false;

        if (hundredMeterAwayIndex === -1) {
            // Aucun point à 50m devant. On est en fin d'itinéraire :
            // on utilise toujours la direction du dernier segment.
            targetIndex = coordinates.length - 1;
            useSegmentBearing = true;
        } else {
            targetIndex = hundredMeterAwayIndex + searchStart;
        }

        let bearing;
        if (useSegmentBearing) {
            // Utiliser la direction du dernier segment de l'itinéraire
            let p1 = coordinates[Math.max(0, targetIndex - 1)];
            let p2 = coordinates[targetIndex];
            bearing = getViMain().calculateBearing(p1[0], p1[1], p2[0], p2[1]);
        } else {
            bearing = getViMain().calculateBearing(
                currentLng,
                currentLat,
                coordinates[targetIndex][0],
                coordinates[targetIndex][1]
            );
        }

        let map = getViMain().map;
        map.easeTo({
            pitch: 60,
            bearing,
            duration: 1_600,
        });
        setTimeout(() => {
            if (!document.body.contains(this)) {
                return;
            }
            if (!getViMain().isGeolocateActive) {
                getViMain().geolocate.trigger();
            }
        }, 1_600);
    }

}

customElements.define("vi-follow-panel", FollowPanel); 
