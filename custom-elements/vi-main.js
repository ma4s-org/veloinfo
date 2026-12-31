import * as maplibregl from '/node_modules/maplibre-gl/dist/maplibre-gl.mjs';
import '/custom-elements/vi-follow-panel.js';
import '/custom-elements/vi-route-panel.js';
import RouteSearching from '/custom-elements/vi-route-searching.js';
import '/custom-elements/vi-search-input.js';
import '/custom-elements/vi-menu.js';
import '/custom-elements/vi-install-ios.js';
import '/custom-elements/vi-install-android.js';
import '/custom-elements/vi-install-banner.js';
import '/custom-elements/vi-mobilizon-events.js';
import '/custom-elements/vi-onboarding.js';
import '/custom-elements/vi-route-define.js';
import SegmentPanel from '/custom-elements/vi-segment-panel.js';
import PointPanel from '/custom-elements/vi-point-panel.js';
import SnowRemovalPanel from '/custom-elements/vi-snow-removal-panel.js';
import ReportPanel from '/custom-elements/vi-report-panel.js';
import '/custom-elements/vi-change-start.js';
import '/custom-elements/vi-info.js';
import ViLayers from './vi-layers.js';
import ViInfo from './vi-info.js';
import ViRouteVerteSummary from './vi-route-verte-summary.js';
import { registerViMain } from '/custom-elements/vi-context.js';
import { replaceState } from '/custom-elements/vi-install-utils.js';

const html = String.raw;

// Constantes de couleurs
const MARKER_COLORS = {
  START: "#f00",      // Rouge pour le départ d'itinéraire (GPS)
  END: "#00f",        // Bleu pour l'arrivée / point cliqué
  SEGMENT_START: "#ffa500"  // Orange pour le début du segment sélectionné
};

const LAYERS = {
  SAFE: "selected_safe",
  FAST: "selected_fast",
  SELECTED: "selected",
  SEARCHED: "searched_route"
};

// Images de sprite accessibles à la demande
const SPRITE_IMAGES = {
  'bike-parking': '/pub/bicycle-parking.png',
  'drinking-water': '/pub/drinking_water.png',
  'bike-shop': '/pub/bike_shop.png',
  'bicycle_repair_station': '/pub/bicycle_repair_station.png',
  'bixi': '/pub/bixi.png',
  'snow': '/pub/snow-margin.png',
  'oneway': '/pub/oneway.png'
};

class ViMain extends HTMLElement {
  constructor() {
    super();
    this._loadingImages = new Set();
    this._missingPhotoPromises = new Map();
    this._reportPhotoPlaceholder = null;
    this._isReporting = false;  // Mode "signaler" activé
    this._reportingSegment = null;  // Segment en cours de signalement
    this._segmentStart = null;  // Point de départ du segment actuel (pour modifier la fin)
    this.soundEnabled = document.cookie.includes('sound_enabled=1');  // Annonces vocales depuis le cookie
    // Thème : suivre automatiquement le mode clair/sombre du navigateur
    this.theme = (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches) ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', this.theme);
    this.innerHTML = html`
            <div id="map">
                <a rel="me" href="https://mastodon.social/@MartinNHamel"></a>
                <vi-search-input id="search"></vi-search-input>
                <div id="info"></div>
                <vi-menu></vi-menu>
                <div id="buttons"
                    style="position: absolute; top: calc(142px + env(safe-area-inset-top, 0px)); right: calc(6px + env(safe-area-inset-right, 0px)); padding: 4px; z-index: 10">
                    <div id="layers_button" role="button" tabindex="0" title="Légende" aria-label="Légende"
                        style="border-radius: 0.375rem; border: 1px solid var(--vi-border, rgb(209 213 219)); cursor: pointer; background-color: var(--vi-surface, rgb(255 255 255)); line-height: 0;">
                        <img style="width: 29px; height: 29px; display: block; border-radius: 0.375rem;" src="/pub/layers.png" alt="">
                    </div>
                    <div id="sound_button"
                        style="border-radius: 0.375rem; border-width: 1px; border-color: rgb(209 213 219); margin-top: 4px;
                               display: none; justify-content: center; align-items: center; background-color: var(--vi-surface,white);
                               width: 31px; height: 31px; cursor: pointer;">
                        <span id="sound_icon" style="font-size: 18px;">
                            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#999" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon>
                                <line x1="23" y1="9" x2="17" y2="15"></line>
                                <line x1="17" y1="9" x2="23" y2="15"></line>
                            </svg>
                        </span>
                    </div>
                    <div id="speed_container"
                        style="justify-content: center; align-items: center; width: 31px; height: 31px;
                                background-color: var(--vi-surface,white); margin-top: 4px; padding: 4px; border-radius: 0.375rem;
                                border-width: 1px; border-color: rgb(209 213 219); display: none;">
                        <div id="speed_value"
                            style="font-size: 1.2em; font-weight: bold; justify-content: center; align-items: center;">
                            0
                        </div>
                    </div>
                </div>
                <vi-mobilizon-events></vi-mobilizon-events>
                <vi-onboarding></vi-onboarding>
            </div>
            <vi-install-banner></vi-install-banner>
        `;
  }

  connectedCallback() {
    registerViMain(this);
    this.addMap();

    // Suivre le réglage du navigateur en direct et recharger le thème automatiquement
    const mq = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)');
    if (mq) {
      mq.addEventListener('change', (e) => {
        this.setTheme(e.matches ? 'dark' : 'light');
      });
    }

    // Mettre à jour l'icône son selon l'état du cookie
    if (this.soundEnabled) {
      this.querySelector('#sound_icon').innerHTML = `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#1a73e8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M19.07 4.93a10 10 0 0 1 0 14.14M15.54 8.46a5 5 0 0 1 0 7.07"></path></svg>`;
    }

    const layersButton = this.querySelector('#layers_button');
    layersButton.addEventListener('click', () => {
      const info = this.querySelector("#info");
      let viLayers = new ViLayers(this);
      info.innerHTML = ``;
      info.appendChild(viLayers);
    });
    layersButton.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        layersButton.click();
      }
    });

    this.querySelector('#sound_button').addEventListener('click', () => {
      this.soundEnabled = !this.soundEnabled;
      document.cookie = `sound_enabled=${this.soundEnabled ? '1' : '0'};max-age=31536000;path=/;samesite=strict`;
      let iconSvg = this.soundEnabled
        ? `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#1a73e8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M19.07 4.93a10 10 0 0 1 0 14.14M15.54 8.46a5 5 0 0 1 0 7.07"></path></svg>`
        : `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#999" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><line x1="23" y1="9" x2="17" y2="15"></line><line x1="17" y1="9" x2="23" y2="15"></line></svg>`;
      this.querySelector('#sound_icon').innerHTML = iconSvg;
      if (this.soundEnabled && 'speechSynthesis' in window) {
        let utterance = new SpeechSynthesisUtterance('Annonces vocales activées');
        utterance.lang = 'fr-FR';
        speechSynthesis.speak(utterance);
      }
    });

    // Vérifier si des paramètres de route sont dans l'URL
    this.checkRouteParams();
  }

  checkRouteParams() {
    const params = new URLSearchParams(window.location.search);
    if (params.has("start_lng") && params.has("start_lat") && params.has("end_lng") && params.has("end_lat")) {
      const startLng = parseFloat(params.get("start_lng"));
      const startLat = parseFloat(params.get("start_lat"));
      const endLng = parseFloat(params.get("end_lng"));
      const endLat = parseFloat(params.get("end_lat"));

      // Créer les marqueurs
      this.setMarkers(startLng, startLat, endLng, endLat);

      // Attendre que la carte soit chargée avant de calculer la route. Le
      // départ vient du lien partagé : pas de demande de géolocalisation.
      if (this.map.loaded()) {
        this.route({ useExistingStart: true });
      } else {
        this.map.once('load', () => {
          this.route({ useExistingStart: true });
        });
      }
    } else if (params.has("point_lng") && params.has("point_lat")) {
      const pointLng = parseFloat(params.get("point_lng"));
      const pointLat = parseFloat(params.get("point_lat"));

      // Afficher le marqueur du point recherché
      if (this.start_marker) this.start_marker.remove();
      this.start_marker = new maplibregl.Marker({ color: "#00f" })
        .setLngLat([pointLng, pointLat])
        .addTo(this.map);
      // Marquer ce marqueur comme temporaire (créé via URL params)
      this.start_marker.getElement().setAttribute('data-temp', 'true');

      // Afficher le point panel (itinéraire, signaler, annuler)
      const loadPointPanel = async () => {
        const response = await fetch(`/point_panel_lng_lat/${pointLng}/${pointLat}`);
        const json = await response.json();
        const pointPanel = new PointPanel(json.name, { lng: pointLng, lat: pointLat }, null, false, null, json);
        this.querySelector("#info").innerHTML = ``;
        this.querySelector("#info").appendChild(pointPanel);
      };
      if (this.map.loaded()) {
        loadPointPanel();
      } else {
        this.map.once('load', () => loadPointPanel());
      }
    } else if (params.has("report")) {
      // Lien profond vers une contribution, utilisé notamment par les
      // messages publiés sur le Fédivers.
      const reportId = parseInt(params.get("report"));
      if (!Number.isFinite(reportId)) return;

      const loadReport = async () => {
        const response = await fetch(`/segment_panel/id/${reportId}`, { credentials: 'same-origin' });
        if (!response.ok) return;
        const data = await response.json();
        if (!data.geom_json || data.geom_json.trim() === "") {
          this.querySelector("#info").appendChild(new ReportPanel(reportId));
          return;
        }

        const geom = JSON.parse(data.geom_json);
        let coords = [];
        if (Array.isArray(geom)) {
          geom.forEach(line => coords.push(...line));
        } else if (geom.type === "Polygon") {
          coords = geom.coordinates[0];
        } else if (geom.type === "MultiPolygon") {
          coords = geom.coordinates[0][0];
        } else if (geom.type === "LineString") {
          coords = geom.coordinates;
        }
        if (coords.length === 0) {
          this.querySelector("#info").appendChild(new ReportPanel(reportId));
          return;
        }

        const bounds = new maplibregl.LngLatBounds();
        coords.forEach(coord => bounds.extend(coord));
        this.map.once('moveend', () => {
          this.querySelector("#info").appendChild(new ReportPanel(reportId));
        });
        this.map.fitBounds(bounds, { padding: 80, maxZoom: 17 });
      };

      if (this.map.loaded()) {
        loadReport();
      } else {
        this.map.once('load', loadReport);
      }
    }
  }

  // Prévient le tracker d'usage de la zone actuellement consultée.
  // Seul le centre de la carte est transmis, jamais la position GPS.
  notifyUsagePosition() {
    if (!this.map) return;
    const center = this.map.getCenter();
    window.dispatchEvent(new CustomEvent('vi-map-position', {
      detail: {
        lat: center.lat,
        lng: center.lng,
        zoom: this.map.getZoom()
      }
    }));
  }

  addMap() {
    let position = null;
    try {
      position = JSON.parse(localStorage.getItem("position"));
    } catch (error) {
      // Stockage indisponible ou contenu illisible : on part de la vue par défaut.
    }
    // Centre par défaut. Si ces valeurs changent, mettre à jour
    // DEFAULT_MAP_LAT / DEFAULT_MAP_LNG dans src/usage.rs.
    let lng = position?.lng ?? -73.39899762303611;
    let lat = position?.lat ?? 45.921066117828786;
    let zoom = position?.zoom ?? 6;
    const params = new URLSearchParams(window.location.search);
    if (params.has("lat") && params.has("lng") && params.has("zoom")) {
      lat = parseFloat(params.get("lat"));
      lng = parseFloat(params.get("lng"));
      zoom = parseFloat(params.get("zoom"));
    }

    // Mémorise la zone initiale avant même le chargement des tuiles. Le
    // tracker d'usage peut ainsi associer la première page vue à une position
    // (sinon les visites très courtes restent « Position inconnue »).
    try {
      localStorage.setItem("position", JSON.stringify({ lng, lat, zoom }));
    } catch (error) {
      // Le suivi fonctionne aussi sans stockage local.
    }

    this.map = new maplibregl.Map({
      container: 'map',
      style: '/style.json',
      center: [lng, lat],
      zoom: zoom,
      minZoom: 5,
      // Un seul contrôle d'attribution : celui ajouté plus bas. Sans cette
      // option, MapLibre en crée un second et les crédits apparaissent en
      // double.
      attributionControl: false
    });

    // Signale immédiatement le centre initial, sans attendre le chargement du
    // style et des tuiles.
    this.notifyUsagePosition();
    // Un lien copié depuis la barre d'adresse garde toujours la vue courante.
    this.syncMapUrl();

    this.map.on('style.load', () => {
      if (!new URLSearchParams(window.location.search).has("mercator")) {
        this.map.setProjection({ type: 'globe' });
      }
    });

    this.map.on("moveend", () => {
      this.applyMapTheme();
      // Remontée fiable de la position après les déplacements programmatiques
      // (fitBounds d'itinéraire, lien profond, etc.), sans attendre le debounce.
      this.notifyUsagePosition();
    });

    // Résout les vignettes des signalements au moment où MapLibre en a besoin
    // (avant la mise en page des tuiles, y compris pour un icon-image dynamique).
    this.map.setMissingStyleImageResolver(async (id) => {
      if (!id.startsWith("report-photo-") || this.map.hasImage(id)) return;
      if (this._missingPhotoPromises.has(id)) {
        await this._missingPhotoPromises.get(id);
        return;
      }
      const fanMatch = /^report-photo-fan-(\d+)-(\d+)$/.exec(id);
      const match = fanMatch ? null : /^report-photo-(\d+)-(\d+)$/.exec(id);
      if (!fanMatch && !match) return;
      const url = fanMatch
        ? `/report/photo/${fanMatch[1]}/fan?v=1&c=${fanMatch[2]}`
        : `/report/photo/${match[1]}?v=3&c=${match[2]}`;
      const promise = (async () => {
        try {
          const res = await this.map.loadImage(url);
          if (!this.map.hasImage(id)) {
            this.map.addImage(id, res.data, { pixelRatio: 2 });
          }
        } catch (_) {
          // styleimagemissing ajoutera l'icône de repli si l'image reste absente.
        } finally {
          this._missingPhotoPromises.delete(id);
        }
      })();
      this._missingPhotoPromises.set(id, promise);
      await promise;
    });

    // Fournir les images manquantes à la demande pour éviter les warnings
    this.map.on('styleimagemissing', async (e) => {
      const id = e.id;
      if (id.startsWith("report-photo-")) {
        if (!this.map.hasImage(id)) {
          this.map.addImage(id, this.getReportPhotoPlaceholder(), { pixelRatio: 2 });
        }
        return;
      }
      const url = SPRITE_IMAGES[id];
      if (!url) return;
      // Avoid duplicate loads while previous addImage is in-flight
      if (this.map.hasImage(id) || this._loadingImages.has(id)) return;
      this._loadingImages.add(id);
      try {
        const res = await this.map.loadImage(url);
        if (!this.map.hasImage(id)) {
          this.map.addImage(id, res.data);
        }
      } catch (_) {
        // ignore
      } finally {
        this._loadingImages.delete(id);
      }
    });

    // Les images seront ajoutées dynamiquement via styleimagemissing

    this.isGeolocateActive = false;
    this.map.addControl(new maplibregl.NavigationControl());
    this.geolocate = new maplibregl.GeolocateControl({
      fitBoundsOptions: { maxZoom: 16.5 },
      positionOptions: { enableHighAccuracy: true },
      trackUserLocation: true
    });
    this.geolocate.on('trackuserlocationstart', () => { this.isGeolocateActive = true; });
    this.geolocate.on('trackuserlocationend', () => { this.isGeolocateActive = false; });
    this.geolocate.on('error', () => { this.isGeolocateActive = false; });
    this.geolocate.on('geolocate', (position) => this.updatePositionState(position));
    this.map.addControl(this.geolocate);
    this.map.addControl(new maplibregl.AttributionControl({
      compact: true
    }));

    this.map.on("load", () => {
      this.applyMapTheme();
      this.notifyUsagePosition();
      setTimeout(() => {
        this.applyMapTheme();
        let layers = null;
        try {
          layers = JSON.parse(localStorage.getItem("layers"));
        } catch (error) {
          // Stockage indisponible : on garde les couches par défaut.
        }
        ["bixi", "bike_parking", "bike_shop", "drinking_water", "bicycle_repair_station"].forEach(layer => {
          const visible = !layers || !layers[layer] || layers[layer] !== "none";
          this.map.setLayoutProperty(layer, 'visibility', visible ? 'visible' : 'none');
        });
        const params = new URLSearchParams(window.location.search);
        if (params.get("rv") === "1") {
          // Mode Routes vertes : afficher les routes vertes, cacher les infra cyclables
          ["route_verte_with_infra", "route_verte_without_infra"].forEach(layer => {
            this.map.setLayoutProperty(layer, 'visibility', 'visible');
          });
          ["cycleway", "cycleway_crossing", "designated", "shared_lane"].forEach(layer => {
            this.map.setLayoutProperty(layer, 'visibility', 'none');
          });
          // Résumé du kilométrage des routes vertes (visible + total)
          const mapDiv = this.querySelector('#map');
          if (mapDiv && !mapDiv.querySelector('vi-route-verte-summary')) {
            mapDiv.appendChild(new ViRouteVerteSummary());
          }
        } else {
          ["route_verte_with_infra", "route_verte_without_infra"].forEach(layer => {
            this.map.setLayoutProperty(layer, 'visibility', 'none');
          });
        }
      }, 1000);
      const params = new URLSearchParams(window.location.search);
      if (!params.has("start_lng")) {
        this.infoPanelUp();
      }
    });

    this.map.on("click", async (event) => {
      // Nettoyer le message temporaire si présent (pour le mode signalement)
      if (this.temp_message) {
        this.temp_message.remove();
        this.temp_message = null;
      }

      // Un clic sur une zone rouge de travaux se comporte comme un clic
      // ordinaire : il place le pointeur et ouvre le panneau habituel
      // (itinéraire, signaler, annuler), enrichi des détails des travaux.
      // On laisse le clic aux panneaux de sélection quand l'utilisateur est en
      // train de choisir un segment ou un nouveau point de départ.
      const isSelectingSegment =
        !!document.querySelector('vi-segment-panel') ||
        !!document.querySelector('vi-change-start') ||
        this._isReporting ||
        (!!this._firstClick && !document.getElementById("point_panel"));
      if (!isSelectingSegment && await this.showReportDetails(event)) {
        return;
      }

      const roadWorkIds = isSelectingSegment ? [] : this.getRoadWorkIds(event);

      if (roadWorkIds.length === 0 && !isSelectingSegment && await this.showSnowRemovalDetails(event)) {
        return;
      }

      if (
        roadWorkIds.length > 0 ||
        document.querySelector('vi-change-start') ||
        document.getElementById("info_panel_up") ||
        document.getElementById("info_panel_down") ||
        document.querySelector('vi-segment-panel') ||
        document.getElementById("layers") ||
        document.getElementById("point_panel") ||
        document.getElementById("snow_removal_panel")
      ) {
        this.select(event, roadWorkIds);
      }
    });

    let timeout = null;
    this.map.on("move", () => {
      if (timeout) clearTimeout(timeout);
      timeout = setTimeout(() => {
        const map = this.map;
        // La position de suivi passe en premier : une erreur de l'URL ou du
        // stockage local ne doit pas empêcher sa remontée (surtout dans le
        // WebView Facebook, où history.replaceState peut être capricieux).
        this.notifyUsagePosition();
        try {
          localStorage.setItem("position", JSON.stringify({
            lng: map.getCenter().lng,
            lat: map.getCenter().lat,
            zoom: map.getZoom()
          }));
        } catch (error) {
          // Stockage indisponible : la carte reste fonctionnelle.
        }
        this.syncMapUrl();
        if (this.querySelector('#info_panel_up')) {
          this.infoPanelUp();
        }
      }, 1000);
    });
  }

  // Met à jour la dernière position connue et l'affichage de la vitesse.
  // Appelé uniquement après une action explicite de l'utilisateur (bouton de
  // localisation, recherche d'itinéraire, suivi d'itinéraire) : plus de
  // demande de géolocalisation automatique au chargement.
  updatePositionState(position) {
    if (!position?.coords) return;
    this._lastPosition = {
      lat: position.coords.latitude,
      lng: position.coords.longitude,
      accuracy: position.coords.accuracy,
      speed: position.coords.speed
    };

    const speed = position.coords.speed ? position.coords.speed * 3.6 : 0;
    const speedValue = document.getElementById("speed_value");
    if (speedValue) {
      speedValue.textContent = speed.toFixed(0);
      speedValue.parentElement.style.display = (speed === 0 || speed == null) ? "none" : "flex";
    }
  }

  locateUser() {
    if (!this.geolocate) return false;
    return this.geolocate.trigger();
  }

  syncMapUrl() {
    if (!this.map) return;
    try {
      const center = this.map.getCenter();
      const url = new URL(window.location);
      url.searchParams.set('lat', center.lat.toFixed(5));
      url.searchParams.set('lng', center.lng.toFixed(5));
      url.searchParams.set('zoom', this.map.getZoom().toFixed(2));
      replaceState(url);
    } catch (error) {
      console.warn("Mise à jour de l'URL impossible:", error);
    }
  }

  // Méthode helper pour nettoyer les layers et sources
  cleanupLayers(layerNames = [LAYERS.SAFE, LAYERS.FAST, LAYERS.SELECTED]) {
    layerNames.forEach(layer => {
      if (this.map.getLayer(layer)) {
        this.map.removeLayer(layer);
      }
      if (this.map.getSource(layer)) {
        this.map.removeSource(layer);
      }
    });
  }

  // Méthode helper pour gérer les marqueurs
  setMarkers(startLng, startLat, endLng, endLat) {
    if (this.start_marker) this.start_marker.remove();
    this.start_marker = new maplibregl.Marker({ color: MARKER_COLORS.START })
      .setLngLat([startLng, startLat])
      .addTo(this.map);

    if (this.end_marker) this.end_marker.remove();
    this.end_marker = new maplibregl.Marker({ color: MARKER_COLORS.END })
      .setLngLat([endLng, endLat])
      .addTo(this.map);
  }

  // Méthode helper pour mettre à jour l'URL avec les coordonnées de route
  updateRouteUrl(startLng, startLat, endLng, endLat) {
    const url = new URL(window.location);
    url.searchParams.set('start_lng', startLng.toFixed(6));
    url.searchParams.set('start_lat', startLat.toFixed(6));
    url.searchParams.set('end_lng', endLng.toFixed(6));
    url.searchParams.set('end_lat', endLat.toFixed(6));
    replaceState(url);
  }

  // Méthode helper pour mettre à jour l'URL avec le point sélectionné (segment panel)
  updateSegmentUrl(pointLng, pointLat) {
    const url = new URL(window.location);
    url.searchParams.set('point_lng', parseFloat(pointLng).toFixed(6));
    url.searchParams.set('point_lat', parseFloat(pointLat).toFixed(6));
    replaceState(url);
  }

  async infoPanelUp() {
    const bounds = this.map.getBounds();
    const r = await fetch(`/info_panel/up/${bounds._sw.lng}/${bounds._sw.lat}/${bounds._ne.lng}/${bounds._ne.lat}`);
    const json = await r.json();
    // Si pas de contributions, afficher info_panel_down (replié)
    if (!json.contributions || json.contributions.length === 0) {
      json.arrow = null;
    }
    let viInfo = new ViInfo(json);
    this.querySelector("#info").innerHTML = ``;
    this.querySelector('#info').appendChild(viInfo);
  }

  /**
   * Miniature carrée de repli affichée en attendant la vignette d'une photo.
   */
  getReportPhotoPlaceholder() {
    if (this._reportPhotoPlaceholder) return this._reportPhotoPlaceholder;
    const size = 64;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    ctx.beginPath();
    ctx.arc(32, 32, 27, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(255, 255, 255, 0.95)";
    ctx.fill();
    ctx.lineWidth = 4;
    ctx.strokeStyle = "#b91c1c";
    ctx.stroke();
    ctx.font = "30px sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("📷", 32, 34);
    this._reportPhotoPlaceholder = ctx.getImageData(0, 0, size, size);
    return this._reportPhotoPlaceholder;
  }

  /**
   * Ouvre le panneau d'un signalement présent sous le clic.
   *
   * Les signalements sont dessinés au-dessus des autres couches : on les
   * interroge en premier pour qu'un clic sur une contribution citoyenne ouvre
   * bien son détail, même si elle recouvre une zone de travaux.
   *
   * @returns {Promise<boolean>} vrai si un panneau de signalement a été ouvert
   */
  async showReportDetails(event) {
    if (!this.map || !event.point) return false;

    const layers = ["report_photo_fan", "report_photo_single", "report_photo", "report_fill", "report"].filter(layer => {
      if (!this.map.getLayer(layer)) return false;
      return this.map.getLayoutProperty(layer, "visibility") !== "none";
    });
    if (layers.length === 0) return false;

    const { x, y } = event.point;
    const features = this.map.queryRenderedFeatures(
      [[x - 4, y - 4], [x + 4, y + 4]],
      { layers }
    );
    if (features.length === 0) return false;

    const ids = [...new Set(
      features
        .map(feature => feature.properties?.report_id)
        .filter(id => id !== undefined && id !== null)
    )];
    if (ids.length === 0) return false;

    this.querySelector("#info").appendChild(new ReportPanel(ids[0]));
    return true;
  }

  /**
   * Retourne les identifiants des travaux présents sous le clic.
   *
   * Seules les couches visibles sont interrogées pour respecter l'affichage de
   * la carte. Une petite marge de 4 px facilite le clic sur les tronçons, qui
   * sont plus fins que les zones.
   *
   * @returns {number[]} identifiants des travaux sous le clic
   */
  getRoadWorkIds(event) {
    if (!this.map || !event.point) return [];

    const layers = ["road_work", "road_work_line", "road_work_point"].filter(layer => {
      if (!this.map.getLayer(layer)) return false;
      return this.map.getLayoutProperty(layer, "visibility") !== "none";
    });
    if (layers.length === 0) return [];

    const { x, y } = event.point;
    const features = this.map.queryRenderedFeatures(
      [[x - 4, y - 4], [x + 4, y + 4]],
      { layers }
    );
    if (features.length === 0) return [];

    return [...new Set(
      features
        .map(feature => feature.properties?.id)
        .filter(id => id !== undefined && id !== null)
    )];
  }

  /**
   * Affiche les détails du déneigement présent sous le clic.
   *
   * La couche par défaut ne contient que les états « en cours » et
   * « planifié » ; les autres états ne sont donc pas cliquables.
   *
   * @returns {Promise<boolean>} vrai si un panneau de déneigement a été ouvert
   */
  async showSnowRemovalDetails(event) {
    if (!this.map || !event.point) return false;

    const layers = [
      "snow_removal_in_progress",
      "snow_removal_planned",
      "snow_removal_fill",
      "snow_removal_light"
    ].filter(layer => {
      if (!this.map.getLayer(layer)) return false;
      return this.map.getLayoutProperty(layer, "visibility") !== "none";
    });
    if (layers.length === 0) return false;

    const { x, y } = event.point;
    const features = this.map.queryRenderedFeatures(
      [[x - 4, y - 4], [x + 4, y + 4]],
      { layers }
    );
    if (features.length === 0) return false;

    // Les identifiants ne sont uniques que par ville et par type.
    const ids = [...new Set(
      features
        .map(feature => {
          const { city, kind, snow_id } = feature.properties || {};
          if (city === undefined || kind === undefined || snow_id === undefined) return null;
          return `${city}:${kind}:${snow_id}`;
        })
        .filter(id => id !== null)
    )];
    if (ids.length === 0) return false;

    const panel = new SnowRemovalPanel(ids, event.lngLat);
    this.querySelector("#info").innerHTML = ``;
    this.querySelector("#info").appendChild(panel);
    return true;
  }

  /**
   * Gère le clic sur la carte pour la sélection de points et segments.
   * 
   * Déclenché par: this.map.on("click", ...) ligne 266
   * Condition: seulement si un panneau est ouvert (vi-change-start, info_panel_*,
   *            segment_panel, layers, point_panel)
   * 
   * COULEURS DES MARQUEURS:
   *   - ORANGE (#ffa500) = début du segment sélectionné
   *   - ROUGE (#f00)     = départ d'itinéraire (GPS)
   *   - BLEU (#00f)      = destination / point cliqué
   * 
   * NOUVEAU FONCTIONNEMENT SELECT (2 clics):
   * 
   * 1. MODE "CHANGER LE DÉPART" (lignes ~474-480)
   *    Condition: vi-change-start présent && this.changeStartDestination existe
   *    Actions:
   *      - Crée start_marker (rouge) aux nouvelles coordonnées du clic
   *      - Crée end_marker (bleu) à this.changeStartDestination
   *      - Nettoie this.changeStartDestination = null
   *      - Lance this.route() pour recalculer l'itinéraire
   *      - RETURN (fin prématurée)
   * 
   * 2. DÉTECTION DE PISTE CYCLABLE (lignes ~484-490)
   *    - queryRenderedFeatures avec boîte 20x20px
   *    - Couches: ['cycleway', 'designated', 'shared_lane']
   *    - Vérifie si segment_panel est déjà ouvert (existingSegmentPanel)
   * 
   * 3. CLIC SUR PISTE CYCLABLE - NOUVEAU FONCTIONNEMENT:
   *    3a. SI _firstClick existe DÉJÀ (2ème clic):
   *        → Appel à /segment_between/{startLng}/{startLat}/{endLng}/{endLat}
   *        → Le serveur retourne un geom qui couvre les deux points
   *        → Affiche vi-segment-panel avec les données
   *        → Réinitialise _firstClick = null
   *        → RETURN
   *    3b. SINON (1er clic):
   *        → Place end_marker (BLEU) au point cliqué
   *        → Stocke _firstClick = { lng, lat }
   *        → NE FAIT AUCUNE SÉLECTION DE WAY
   * 
   * 4. CLIC DANS LE VIDE (lignes ~517-566)
   *    4a. SI segment_panel ouvert:
   *        → this.clear() — supprime les marqueurs de sélection
   *    4b. Réinitialise _firstClick = null
   *    4c. Crée ou déplace end_marker (BLEU) au clic
   *    4d. Vide la source "selected" (LineString vide)
   *    4e. Recherche itérative d'un nom de lieu
   *    4f. Affiche vi-point-panel avec le nom trouvé
   * 
   * @param {Object} event - Événement de clic MapLibre
   * @param {Object} event.lngLat - Coordonnées géographiques du clic
   * @param {Object} event.point - Coordonnées pixels du clic (x, y)
   */
  showPointPanel(lng, lat, name = "", roadWorkIds = []) {
    const point_panel = new PointPanel(name, { lng, lat, name }, null, false, roadWorkIds);
    this.querySelector("#info").innerHTML = ``;
    this.querySelector("#info").appendChild(point_panel);
  }

  async select(event, roadWorkIds = []) {
    // Éviter les exécutions multiples du même clic
    if (this._isSelecting) {
      return;
    }
    this._isSelecting = true;

    try {
      // Nettoyer le marqueur bleu temporaire (chargé via URL params) si présent
      // Ce marqueur est temporaire et doit être supprimé au premier clic
      if (this.start_marker && this.start_marker.getElement()?.getAttribute('data-temp') === 'true') {
        this.start_marker.remove();
        this.start_marker = null;
      }

      // Mode sélection du nouveau point de départ
      if (document.querySelector('vi-change-start') && this.changeStartDestination) {
        // Créer les marqueurs avec les nouvelles coordonnées
        this.setMarkers(event.lngLat.lng, event.lngLat.lat,
          this.changeStartDestination.lng, this.changeStartDestination.lat);
        this.changeStartDestination = null;
        this.route({ useExistingStart: true });
        return;
      }

      // Vérifier si un segment_panel est déjà ouvert
      const existingSegmentPanel = document.querySelector('vi-segment-panel');

      // Vérifier si un point_panel est déjà ouvert
      const existingPointPanel = document.getElementById("point_panel");

      // Mode signalement OU segment existant : un seul clic pour mettre à jour la fin du segment
      if (existingSegmentPanel) {
        // Déterminer le point de départ
        let startLng, startLat;
        if (this._isReporting && this._reportingSegment) {
          // Mode signalement : utiliser le point sauvegardé
          startLng = this._reportingSegment.startLng;
          startLat = this._reportingSegment.startLat;
        } else if (this._segmentStart) {
          // Segment normal : utiliser le point de départ du segment actuel
          startLng = this._segmentStart.lng;
          startLat = this._segmentStart.lat;
        } else {
          // Pas de point de départ connu, laisser le comportement normal
        }

        if (startLng !== undefined && startLat !== undefined) {
          const endLng = event.lngLat.lng;
          const endLat = event.lngLat.lat;

          // Appel au serveur pour recalculer la géométrie du segment avec la nouvelle fin
          // Le serveur connaît la forme réelle de la rue (pas juste un buffer simplifié)
          const response = await fetch(`/segment_between/${startLng}/${startLat}/${endLng}/${endLat}`);
          const jsonData = await response.json();

          // Mettre à jour la source avec la nouvelle géométrie du serveur
          if (jsonData.geom_json && this.map.getSource("selected")) {
            this.map.getSource("selected").setData(JSON.parse(jsonData.geom_json));
          }

          // Mettre à jour le segment-panel avec la nouvelle géométrie
          if (existingSegmentPanel && jsonData.geom_json) {
            existingSegmentPanel.updateSegment({
              geom_json: jsonData.geom_json,
              startLng, startLat, endLng, endLat
            });
          }

          // Mettre à jour l'URL
          this.updateSegmentUrl(endLng, endLat);

          // Réinitialiser le mode signalement si actif
          if (this._isReporting) {
            this._isReporting = false;
            this._reportingSegment = null;
          }

          // Mettre à jour le point de départ du segment pour les prochains clics
          this._segmentStart = { lng: startLng, lat: startLat };

          // Réinitialiser le premier clic
          this._firstClick = null;
          return;
        }
      }

      // Si un point_panel est ouvert (et pas en mode signalement), on ne crée pas de segment
      if (existingPointPanel && !this._isReporting) {
        // Mettre à jour le marker bleu
        if (this.end_marker) {
          this.end_marker.setLngLat([event.lngLat.lng, event.lngLat.lat]);
        } else {
          this.end_marker = new maplibregl.Marker({ color: MARKER_COLORS.END })
            .setLngLat([event.lngLat.lng, event.lngLat.lat])
            .addTo(this.map);
        }

        // Mettre à jour le panneau (nom, coordonnées et travaux éventuels)
        this.showPointPanel(event.lngLat.lng, event.lngLat.lat, "", roadWorkIds);

        // Mettre à jour l'URL
        this.updateSegmentUrl(event.lngLat.lng, event.lngLat.lat);

        // Réinitialiser _firstClick pour éviter de créer un segment au prochain clic
        this._firstClick = null;
        return;
      }

      // 2ème clic : on a déjà un premier point → créer un segment avec buffer 10m
      if (this._firstClick) {
        // 2ème clic : on a déjà un premier point → créer un segment avec buffer 10m
        const startLng = this._firstClick.lng;
        const startLat = this._firstClick.lat;
        const endLng = event.lngLat.lng;
        const endLat = event.lngLat.lat;

        // Vérifier si les deux points sont identiques (ou très proches) → créer un cercle
        const distance = Math.sqrt(Math.pow(endLng - startLng, 2) + Math.pow(endLat - startLat, 2));
        const isSamePoint = distance < 0.0001; // ~10 mètres

        // Fonction pour créer un buffer avec extrémités arrondies
        // 10 mètres pour modifications (garde la largeur du segment existant)
        // 0.3 mètres pour le cercle initial en mode signalement (premier clic seulement)
        const bufferMeters = 10;
        const createBuffer = (lng1, lat1, lng2, lat2, bufferMeters = 10, isCircle = false) => {
          // Conversion mètres → degrés
          const avgLat = (lat1 + lat2) / 2;
          const latDeg = bufferMeters / 111320;
          const lngDeg = bufferMeters / (111320 * Math.cos(avgLat * Math.PI / 180));

          // Si c'est un cercle (points identiques), pas besoin de calculs de direction
          if (isCircle) {
            const points = 32;
            const coords = [];
            for (let i = 0; i < points; i++) {
              const angle = (2 * Math.PI * i) / points;
              coords.push([
                lng1 + lngDeg * Math.cos(angle),
                lat1 + latDeg * Math.sin(angle)
              ]);
            }
            coords.push(coords[0]); // Fermer
            return {
              type: "Polygon",
              coordinates: [coords]
            };
          }

          // Vecteurs de base
          const dx = lng2 - lng1;
          const dy = lat2 - lat1;
          const length = Math.sqrt(dx * dx + dy * dy);

          // Vecteurs unitaires
          const dirX = dx / length;   // direction de la ligne
          const dirY = dy / length;
          const perpX = -dy / length; // perpendiculaire (90° gauche)
          const perpY = dx / length;

          const arcPoints = 8;
          const coords = [];

          // 1. Ligne droite côté supérieur (de start à end)
          coords.push([lng1 + perpX * lngDeg, lat1 + perpY * latDeg]);
          coords.push([lng2 + perpX * lngDeg, lat2 + perpY * latDeg]);

          // 2. Demi-cercle à la FIN (de +perp à -perp, dans le sens de la ligne)
          for (let i = 1; i < arcPoints; i++) {
            const angle = (Math.PI * i / arcPoints); // 0 à PI
            // cos(angle)*perp + sin(angle)*dir donne l'arc vers l'avant
            coords.push([
              lng2 + lngDeg * Math.cos(angle) * perpX + lngDeg * Math.sin(angle) * dirX,
              lat2 + latDeg * Math.cos(angle) * perpY + latDeg * Math.sin(angle) * dirY
            ]);
          }

          // 3. Ligne droite côté inférieur (de end à start)
          coords.push([lng2 - perpX * lngDeg, lat2 - perpY * latDeg]);
          coords.push([lng1 - perpX * lngDeg, lat1 - perpY * latDeg]);

          // 4. Demi-cercle au DÉPART (de -perp à +perp, sens opposé à la ligne)
          for (let i = 1; i < arcPoints; i++) {
            const angle = (Math.PI * i / arcPoints); // 0 à PI
            // -cos(angle)*perp - sin(angle)*dir donne l'arc vers l'arrière
            coords.push([
              lng1 - lngDeg * Math.cos(angle) * perpX - lngDeg * Math.sin(angle) * dirX,
              lat1 - lngDeg * Math.cos(angle) * perpY - lngDeg * Math.sin(angle) * dirY
            ]);
          }

          coords.push(coords[0]); // Fermer

          return {
            type: "Polygon",
            coordinates: [coords]
          };
        };

        const polygon = createBuffer(startLng, startLat, endLng, endLat, bufferMeters, isSamePoint);

        // Ajouter la source et le layer de sélection avec extrémités arrondies
        // En mode signalement, utiliser le rouge (couleur des reports), sinon le bleu (sélection)
        const selectedColor = this._isReporting ? "#ff0000" : "#0000ff";
        if (this.map.getSource("selected")) {
          this.map.getSource("selected").setData(polygon);
        } else {
          this.map.addSource("selected", {
            type: "geojson",
            data: polygon
          });
        }

        // Layer de remplissage
        if (!this.map.getLayer("selected")) {
          this.map.addLayer({
            id: "selected",
            type: "fill",
            source: "selected",
            paint: {
              "fill-color": selectedColor,
              "fill-opacity": 0.3,
              "fill-antialias": true
            }
          });
        } else {
          this.map.setPaintProperty("selected", "fill-color", selectedColor);
        }

        // Layer de contour
        if (!this.map.getLayer("selected-outline")) {
          this.map.addLayer({
            id: "selected-outline",
            type: "line",
            source: "selected",
            paint: {
              "line-color": selectedColor,
              "line-width": 2
            }
          });
        } else {
          this.map.setPaintProperty("selected-outline", "line-color", selectedColor);
        }

        // Pas de zoom automatique - l'utilisateur garde le contrôle de la vue

        // Récupérer le nom utilisateur depuis le cookie uuid
        let userNameResp = await fetch('/user_name', { credentials: 'same-origin' });
        let userNameData = await userNameResp.json();

        // Données pour le segment panel
        const jsonData = {
          way_ids: "",
          score_circle: { score: -1 },
          segment_name: this._isReporting ? "Segment à signaler" : "Segment sélectionné",
          score_selector: "",
          comment: "",
          edit: this._isReporting,
          is_reporting: this._isReporting,
          photo_ids: [],
          geom_json: JSON.stringify(polygon),
          fit_bounds: false,
          user_name: userNameData.user_name || "",
          martin_url: `${window.location.origin}/martin`
        };

        const segment_panel = new SegmentPanel(jsonData);
        this.querySelector("#info").innerHTML = ``;
        this.querySelector("#info").appendChild(segment_panel);

        // Mettre à jour l'URL avec la destination choisie
        this.updateSegmentUrl(endLng, endLat);

        // Réinitialiser le mode signalement
        this._isReporting = false;
        this._reportingSegment = null;

        // Mettre à jour le point de départ du segment pour les prochains clics
        this._segmentStart = { lng: startLng, lat: startLat };

        // Réinitialiser le premier clic
        this._firstClick = null;
        return;
      }

      // 1er clic : stocker le point et placer le marqueur BLEU (destination)
      this._firstClick = { lng: event.lngLat.lng, lat: event.lngLat.lat };

      // end_marker au point cliqué
      if (this.end_marker) {
        this.end_marker.setLngLat([event.lngLat.lng, event.lngLat.lat]);
      } else {
        this.end_marker = new maplibregl.Marker({ color: MARKER_COLORS.END })
          .setLngLat([event.lngLat.lng, event.lngLat.lat])
          .addTo(this.map);
      }

      // Afficher un point_panel
      this.showPointPanel(event.lngLat.lng, event.lngLat.lat, "", roadWorkIds);

      // Mettre à jour l'URL
      this.updateSegmentUrl(event.lngLat.lng, event.lngLat.lat);

    } finally {
      // Délai basé sur le zoom pour éviter les conflits
      const zoom = this.map.getZoom();
      const delay = zoom < 10 ? 500 : 300; // Plus long à faible zoom
      setTimeout(() => {
        this._isSelecting = false;
      }, delay);
    }
  }

  async clear() {
    if (this.start_marker) {
      this.start_marker.remove();
      this.start_marker = null;
    }
    if (this.end_marker) {
      this.end_marker.remove();
      this.end_marker = null;
    }
    this._firstClick = null;
    this._segmentStart = null;
    this._isReporting = false;
    this._reportingSegment = null;
    [
      "selected_safe",
      "selected_fast",
      "searched_route",
      "selected",
      "selected-outline"
    ].forEach(layer => {
      if (this.map.getLayer(layer)) this.map.removeLayer(layer);
    });
    [
      "selected_safe",
      "selected_fast",
      "searched_route",
      "selected",
      "selected-outline"
    ].forEach(source => {
      if (this.map.getSource(source)) this.map.removeSource(source);
    });


    // Affiche le panneau d'info
    let viInfo = new ViInfo(null);
    this.querySelector("#info").innerHTML = ``;
    this.querySelector('#info').appendChild(viInfo);

    // Nettoie les paramètres d'itinéraire et de point dans l'URL
    const url = new URL(window.location);
    let urlChanged = false;
    ["point_lng", "point_lat", "start_lng", "start_lat", "end_lng", "end_lat"].forEach(p => {
      if (url.searchParams.has(p)) {
        url.searchParams.delete(p);
        urlChanged = true;
      }
    });
    if (urlChanged) {
      replaceState(url);
    }
  }

  async route({ useExistingStart = false } = {}) {
    // Vérifier qu'on a une destination (end_marker)
    if (!this.end_marker) {
      console.warn("route() : pas de destination (end_marker)");
      return;
    }

    window.viUsage?.track('route');

    // Un départ déjà positionné (lien d'itinéraire partagé ou « changer le
    // départ ») est conservé : calcul direct, sans redemander la position GPS.
    const existingStart = useExistingStart
      && this.start_marker
      && this.start_marker.getElement()?.getAttribute('data-temp') !== 'true'
      ? this.start_marker.getLngLat()
      : null;
    if (existingStart) {
      const info = document.getElementById("info");
      const routeSearching = new RouteSearching();
      info.innerHTML = ``;
      info.appendChild(routeSearching);
      return;
    }

    // Quand on clique "Itinéraire", on utilise TOUJOURS la GPS comme départ
    // On supprime le marqueur de segment (ORANGE) s'il existe
    if (this.start_marker) {
      this.start_marker.remove();
      this.start_marker = null;
    }

    // Créer le marqueur de départ ROUGE depuis la géolocalisation
    const position = this.getLastPosition();
    if (!position) {
      // Pas de GPS → afficher RouteSearching quand même, il gérera la demande GPS
      // ou proposera "entrer votre position manuellement"
      const info = document.getElementById("info");
      const routeSearching = new RouteSearching(this);
      info.innerHTML = ``;
      info.appendChild(routeSearching);
      return;
    }

    this.start_marker = new maplibregl.Marker({ color: MARKER_COLORS.START })
      .setLngLat([position.lng, position.lat])
      .addTo(this.map);

    // Centrer la carte pour voir les deux marqueurs
    const bounds = new maplibregl.LngLatBounds();
    bounds.extend([position.lng, position.lat]);
    bounds.extend([this.end_marker.getLngLat().lng, this.end_marker.getLngLat().lat]);
    this.map.fitBounds(bounds, { padding: 50 });

    const info = document.getElementById("info");
    const routeSearching = new RouteSearching(this);
    info.innerHTML = ``;
    info.appendChild(routeSearching);
  }


  fitBounds(geom) {
    return geom.reduce(
      ([min, max], coord) => [
        [Math.min(coord[0], min[0]), Math.min(coord[1], min[1])],
        [Math.max(coord[0], max[0]), Math.max(coord[1], max[1])]
      ],
      [[Infinity, Infinity], [-Infinity, -Infinity]]
    );
  }

  calculateBearing(lon1, lat1, lon2, lat2) {
    lon1 *= Math.PI / 180.0;
    lat1 *= Math.PI / 180.0;
    lon2 *= Math.PI / 180.0;
    lat2 *= Math.PI / 180.0;
    const y = Math.sin(lon2 - lon1) * Math.cos(lat2);
    const x = Math.cos(lat1) * Math.sin(lat2) - Math.sin(lat1) * Math.cos(lat2) * Math.cos(lon2 - lon1);
    let bearing = Math.atan2(y, x) * (180 / Math.PI);
    return (bearing + 360) % 360;
  }

  calculateDistance(lat1, lon1, lat2, lon2) {
    const R = 6371;
    const φ1 = lat1 * Math.PI / 180;
    const φ2 = lat2 * Math.PI / 180;
    const Δφ = (lat2 - lat1) * Math.PI / 180;
    const Δλ = (lon2 - lon1) * Math.PI / 180;
    const a = Math.sin(Δφ / 2) ** 2 +
      Math.cos(φ1) * Math.cos(φ2) *
      Math.sin(Δλ / 2) ** 2;
    const c = 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
    return R * c;
  }

  calculateTotalDistance(coordinates, index = 0) {
    if (!coordinates || coordinates.length === 0) return 0;
    this.distanceCache = this.distanceCache || {};
    if (index in this.distanceCache) return this.distanceCache[index];

    let totalDistance = 0;
    for (let i = index; i < coordinates.length - 1; i++) {
      totalDistance += this.calculateDistance(
        coordinates[i][1], coordinates[i][0],
        coordinates[i + 1][1], coordinates[i + 1][0]
      );
    }
    this.distanceCache[index] = totalDistance;
    return totalDistance;
  }

  clearDistanceCache() {
    this.distanceCache = {};
  }

  getLastPosition() {
    return this._lastPosition || null;
  }

  stopBackgroundGeolocation() {
    if (this._geoWatchId != null && navigator.geolocation) {
      navigator.geolocation.clearWatch(this._geoWatchId);
      this._geoWatchId = null;
    }
  }

  setTheme(theme) {
    this.theme = theme === 'dark' ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', this.theme);
    this.applyMapTheme();
  }

  // Recoloure le fond de carte (fond, eau, routes, bâtiments, labels) selon le thème.
  // Les calques de données (pistes cyclables, reports, etc.) gardent leurs couleurs,
  // sauf la neige au sol dont le motif clair est atténué en mode sombre.
  applyMapTheme() {
    if (!this.map || !this.map.isStyleLoaded()) return;
    const dark = this.theme === 'dark';
    const set = (layer, prop, light, darkVal) => {
      if (!this.map.getLayer(layer)) return;
      try {
        this.map.setPaintProperty(layer, prop, dark ? darkVal : light);
      } catch (_) { /* propriété inapplicable au calque */ }
    };

    // Fond
    set('Background', 'background-color', 'hsl(30,25%,98%)', '#14171c');
    // Eau et rivières
    set('Ocean', 'fill-color', '#aad3df', '#1b2631');
    ['Water', 'Water_far', 'River', 'River_way', 'River_far', 'Waterway_other'].forEach(l => {
      set(l, 'fill-color', 'hsl(187, 36%, 87%)', '#223545');
      set(l, 'line-color', 'hsl(187,37%,87%)', '#2a4152');
    });
    // Végétation et terrains
    set('Residential', 'fill-color', 'hsl(0, 0%, 94%)', '#1b1f26');
    set('Landcover', 'fill-color', 'hsl(96, 44%, 79%)', '#1d2620');
    set('Landcover_far', 'fill-color', 'hsl(96, 44%, 79%)', '#1d2620');
    set('Forest', 'fill-color', 'hsla(96, 44%, 79%, 0.15)', 'rgba(46, 66, 52, 0.35)');
    set('Forest_far', 'fill-color', 'hsla(96, 44%, 79%, 0.15)', 'rgba(46, 66, 52, 0.35)');
    set('Stadium', 'fill-color', 'hsl(86,57%,88%)', '#232a21');
    set('Stadium', 'fill-outline-color', 'hsl(85,26%,77%)', '#39442f');
    // Bâtiments
    set('Building', 'fill-color', 'hsl(0,0%,92%)', '#13161c');
    set('Building top', 'fill-color', 'hsl(0, 0%, 92%)', '#16191f');
    set('Building top', 'fill-outline-color', 'hsl(0, 0%, 92%)', '#333d47');
    // Routes
    set('Road network', 'line-color', 'hsl(0, 0%, 100%)', '#2a3039');
    set('Road network outline', 'line-color', 'hsl(0, 0%, 60%)', '#0a0c0f');
    set('Path', 'line-color', 'hsl(0, 0%, 80%)', '#1f242b');
    set('Path outline', 'line-color', 'hsl(0, 0%, 100%)', '#1a1f26');
    set('Footway', 'line-color', 'hsl(0, 0%, 80%)', '#1f242b');
    set('Tunnel', 'line-color', 'hsl(0, 0%, 97%)', '#1a1f26');
    set('Tunnel path', 'line-color', 'hsl(0, 0%, 90%)', '#1f242b');
    set('Tunnel outline', 'line-color', 'hsl(0, 0%, 85%)', '#151920');
    set('Aeroway', 'line-color', 'hsl(0, 0%, 87%)', '#29303a');
    // Chemins de fer
    set('Railway', 'line-color', 'hsl(0, 0%, 80%)', '#2a3038');
    set('Railway dash', 'line-color', 'hsl(0, 0%, 100%)', '#454c55');
    set('Railway tunnel', 'line-color', 'hsl(0, 0%, 80%)', '#1b2027');
    set('Railway tunnel dash', 'line-color', 'hsl(0, 0%, 95%)', '#2b323c');
    set('Ferry', 'line-color', 'hsl(187,37%,66%)', '#324b5c');
    // Frontières
    set('Country border', 'line-color', 'hsl(354, 33%, 88%)', '#8a8487');
    set('Other border', 'line-color', 'hsl(356, 32%, 83%)', '#6a6466');
    set('Other border dash', 'line-color', 'hsl(356, 32%, 83%)', '#6a6466');
    set('Disputed border', 'line-color', 'hsl(354, 33%, 88%)', '#8a8487');
    // Neige au sol : le motif (snow-margin.png) est très clair, on le rend discret en mode sombre.
    set('city_snow', 'fill-opacity', 0.5, 0.18);
    // Labels : texte clair sur halo sombre (ou l'inverse en clair)
    const labelLayers = ['Ocean labels', 'Sea labels', 'Lakeline labels', 'River_name labels', 'Road labels', 'Village labels', 'Town labels', 'State labels', 'City labels', 'name'];
    labelLayers.forEach(l => {
      set(l, 'text-color', 'hsl(204, 11%, 47%)', '#c9d0d6');
      set(l, 'text-halo-color', 'hsl(0,0%,100%)', '#12151a');
    });
  }
}

customElements.define('vi-main', ViMain);

