import PointPanel from "./vi-point-panel.js";
import ViSearchResult from "./vi-search-result.js";
import RouteSearching from "/custom-elements/vi-route-searching.js";
import { getViMain } from '/custom-elements/vi-context.js';
let html = String.raw;

// Couleur BLEU pour la destination
const MARKER_COLORS = {
    END: "#00f"
};

class SearchInput extends HTMLElement {
    query = "";
    selectedIndex = -1;
    abortController = new AbortController();
    searchTimer = null;
    constructor() {
        super();
        // upgrade recentTargets to the new format
        // remove in six months that is in 2025-06-01
        let recentTargets = JSON.parse(localStorage.getItem('recentTargets')) || [];
        for (let i = 0; i < recentTargets.length; i++) {
            if (typeof recentTargets[i] === "string") {
                const regex = /Result\((.*?),(.*?),.*?\/div>(.*?)</s;
                let m = recentTargets[i].match(regex);
                if (m.length === 4) {
                    recentTargets[i] = { lng: m[1].trim(), lat: m[2].trim(), name: m[3].trim() };
                }
            }
        }
        localStorage.setItem('recentTargets', JSON.stringify(recentTargets));
    }

    connectedCallback() {
        let innerHTML = html`
            <div id="top">
                <form onsubmit="return false;">
                    <input id="query" name="query" type="search"
                        placeholder="Rechercher" value="${this.query}" autofocus autocomplete="off" />
                    <input type="hidden" name="lng" value="{{lng}}">
                    <input type="hidden" name="lat" value="{{lat}}">
                </form>
                <div id="search_results" style="background-color: var(--vi-surface,rgb(255 255 255)); display: flex; flex-direction: column; justify-content: center;">
                </div>
            </div>

            <style>
                vi-search-input {
                    justify-content: center;
                    display: flex;
                }

                vi-search-input #top {
                    display: flex;
                    justify-content: center;
                    z-index: 10;
                    position: absolute;
                    top: calc(0.88rem + env(safe-area-inset-top, 0px));
                    flex-direction: column;
                }
                vi-search-input #query {
                    text-align: center;
                    border-radius: 0.5rem;
                    width: 13.25rem;
                    height: 2.25rem;
                } 
            </style>
        `;
        this.innerHTML = innerHTML;
        const queryInput = this.querySelector("#query");
        queryInput.addEventListener("keyup", (event) => this.handleKeyboardNav(event));
        queryInput.addEventListener("focusout", (event) => this.clearResult(event));
        queryInput.addEventListener("click", (event) => this.search(event));
    }

    scheduleSearch(event) {
        clearTimeout(this.searchTimer);
        this.searchTimer = setTimeout(() => {
            this.searchTimer = null;
            this.search(event);
        }, 200);
    }

    handleKeyboardNav(event) {
        const results = this.querySelector("#search_results")?.querySelectorAll("search-result") || [];

        if (event.key === "ArrowDown") {
            event.preventDefault();
            this.selectedIndex = Math.min(this.selectedIndex + 1, results.length - 1);
            this.updateSelection(results);
        } else if (event.key === "ArrowUp") {
            event.preventDefault();
            this.selectedIndex = Math.max(this.selectedIndex - 1, -1);
            this.updateSelection(results);
        } else if (event.key === "Enter") {
            event.preventDefault();
            clearTimeout(this.searchTimer);
            this.searchTimer = null;
            if (this.selectedIndex >= 0 && results[this.selectedIndex]) {
                results[this.selectedIndex].querySelector("div").click();
            } else {
                this.search(event);
            }
            this.querySelector("#search_results").innerHTML = "";
        } else {
            this.selectedIndex = -1;
            this.scheduleSearch(event);
        }
    }

    updateSelection(results) {
        results.forEach((result, index) => {
            if (index === this.selectedIndex) {
                result.classList.add("selected");
            } else {
                result.classList.remove("selected");
            }
        });
    }

    async search(event) {
        this.abortController?.abort();
        this.abortController = new AbortController();
        const signal = this.abortController.signal;

        let map = getViMain().map;
        this.query = this.querySelector("#query").value;
        if (!this.query) {
            this.displayHistory();
            return;
        }
        let lng = map.getCenter().lng;
        let lat = map.getCenter().lat;
        // Si enter on séléctionne le premier résultat
        if (event.key === "Enter") {
            this.querySelector("#search_results div.result")?.click();
            this.querySelector("#search_results").innerHTML = "";
            return;
        }
        let response = await fetch(`/search`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
            body: new URLSearchParams({ query: this.query, lng, lat }).toString(),
            signal
        });
        const searchResults = this.querySelector("#search_results");
        if (searchResults) {
            const results = await response.json();
            let viSearchResult = new ViSearchResult(results.search_results, this.query);
            searchResults.innerHTML = '';
            searchResults.appendChild(viSearchResult);
            this.selectedIndex = -1;
        }
    }

    displayHistory() {
        this.query = this.querySelector("#query");
        if (query.value === "") { // Vérifier si le champ de recherche est vide
            let recentTargets = JSON.parse(localStorage.getItem('recentTargets')) || [];
            let searchResults = this.querySelector("#search_results");
            if (searchResults) {
                searchResults.innerHTML = ""; // Effacer les résultats de recherche existants
                for (let target of recentTargets) {
                    let searchResult = SearchResult.fromJSON(target);
                    if (searchResult) {
                        searchResults.appendChild(searchResult);
                    }
                }
            }
        }
    }

    clearResult() {
        setTimeout(() => {
            const searchResults = this.querySelector("#search_results");
            if (searchResults) {
                searchResults.innerHTML = "";
            }
            const queryInput = this.querySelector("#query");
            if (queryInput) {
                queryInput.value = "";
            }
            this.query = "";
        }, 250);
    }

}

customElements.define('vi-search-input', SearchInput, {});

class SearchResult extends HTMLElement {
    constructor() {
        super();

    }

    connectedCallback() {
        let innerHTML = html`
            <div>
                <div class="circle"></div>
                <div class="name">${this.getAttribute("name")}</div>
                <hr>
            </div>

            <style>
                search-result {
                    display: flex;
                    justify-content: center;
                    margin-top: 0.5rem;
                }
                search-result div {
                    margin: 0.25rem;
                    width: 13.25rem;
                    display: flex;
                    align-items: center;
                    cursor: pointer;
                    font-weight: bold;
                    padding: 0.25rem;
                    border-radius: 0.25rem;
                }
                search-result div:hover {
                    background-color: var(--vi-surface-2, rgba(0, 0, 0, 0.05));
                }
                search-result.selected div {
                    background-color: var(--vi-surface-2, rgba(0, 0, 0, 0.1));
                }
                search-result .circle {
                    background-color: #983f2f;
                    border-radius: 50%;
                    height: 1rem;
                    width: 1rem;
                    margin-right: 0.5rem;
                }
            </style>
        `;
        this.innerHTML = innerHTML;
        this.querySelector("div").addEventListener("click", () => this.clickSearchResult());
    }

    async clickSearchResult() {
        let map = getViMain().map;
        let viMain = getViMain();
        let lng = this.getAttribute("lng");
        let lat = this.getAttribute("lat");
        // Stocker la cible dans le localStorage
        let recentTargets = JSON.parse(localStorage.getItem('recentTargets')) || [];

        let target = this.toJSON();

        // Vérifier si la cible existe déjà dans la liste
        let index = recentTargets.findIndex((element) => element != null && element.lng === target.lng && element.lat === target.lat && element.name === target.name);

        if (index !== -1) {
            // Si oui, supprimer l'ancienne cible de la liste
            recentTargets.splice(index, 1);
        } else if (recentTargets.length >= 15) {
            // Si la liste est pleine et que la cible n'est pas déjà dans la liste, supprimer le plus ancien élément
            recentTargets.pop();
        }

        // Ajouter la nouvelle cible au début de la liste
        recentTargets.unshift(target);
        localStorage.setItem('recentTargets', JSON.stringify(recentTargets));

        // Vider la recherche dans tous les cas
        const searchInput = this.closest('vi-search-input');
        if (searchInput) {
            const searchResults = searchInput.querySelector("#search_results");
            if (searchResults) {
                searchResults.innerHTML = '';
            }
            const queryInput = searchInput.querySelector("#query");
            if (queryInput) {
                queryInput.value = '';
            }
        }

        // Vérifier si on est en mode changeStart
        const changeStartElement = document.querySelector('vi-change-start');
        if (changeStartElement) {
            // Mode changeStart : changer uniquement le départ, la destination reste inchangée
            const destination = viMain.changeStartDestination
                || (viMain.end_marker ? viMain.end_marker.getLngLat() : null);
            if (!destination) {
                return;
            }
            viMain.setMarkers(parseFloat(lng), parseFloat(lat), destination.lng, destination.lat);
            viMain.changeStartDestination = null;
            // Nettoyer l'ancien état
            if (viMain.map.getLayer("searched_route")) {
                viMain.map.removeLayer("searched_route");
            }
            if (viMain.map.getSource("searched_route")) {
                viMain.map.removeSource("searched_route");
            }
            // Lancer RouteSearching directement avec les marqueurs définis :
            // route() remplacerait le départ par la position GPS.
            const info = document.getElementById("info");
            info.innerHTML = ``;
            info.appendChild(new RouteSearching());
            return;
        } else {
            // Mode normal : changer le point de destination
            if (viMain.start_marker) {
                viMain.start_marker.remove();
            }
            if (viMain.end_marker) {
                viMain.end_marker.remove();
                viMain.end_marker = null;
            }
            // Le point choisi via la recherche est la destination : marqueur BLEU (end_marker)
            viMain.end_marker = new maplibregl.Marker({ color: MARKER_COLORS.END })
                .setLngLat([lng, lat])
                .addTo(viMain.map);
        }

        // En mode normal, afficher le point panel
        if (!changeStartElement) {
            let result = await fetch(`/point_panel_lng_lat/${lng}/${lat}`);
            let json = await result.json();
            let pointPanel = new PointPanel(json.name, { lng, lat }, null, false, null, json);
            document.getElementById("info").innerHTML = '';
            document.getElementById("info").appendChild(pointPanel);
        }

        map.flyTo({
            center: [lng, lat],
        });
    }

    toJSON() {
        return {
            lng: this.getAttribute("lng"),
            lat: this.getAttribute("lat"),
            name: this.getAttribute("name"),
        };
    }

    static fromJSON(json) {
        if (!json) {
            return null;
        }
        const element = document.createElement('search-result');
        element.setAttribute("lng", json.lng);
        element.setAttribute("lat", json.lat);
        element.setAttribute("name", json.name);
        return element;
    }

}

customElements.define('search-result', SearchResult, {});
