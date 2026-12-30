// Galerie de photos et visionneuse plein écran partagées par les panneaux
// de signalement, la liste des contributions et les formulaires.

export function resolvePhotoUrl(value) {
    if (!value || value === "null") return null;
    if (value.startsWith("/") || value.startsWith("http://") || value.startsWith("https://")) {
        return value;
    }
    return `/images/${value}`;
}

export function photoThumbUrl(photo) {
    if (!photo) return null;
    if (typeof photo === "string") return resolvePhotoUrl(photo);
    return resolvePhotoUrl(photo.thumb_url || photo.thumbUrl || photo.url || photo.filename);
}

export function photoFullUrl(photo) {
    if (!photo) return null;
    if (typeof photo === "string") return resolvePhotoUrl(photo);
    return resolvePhotoUrl(photo.url || photo.full_url || photo.thumb_url || photo.filename);
}

/**
 * Construit la liste des photos d'un objet API, avec repli sur l'ancien champ
 * `photo_path_thumbnail`.
 */
export function normalizePhotos(data) {
    if (!data) return [];
    if (Array.isArray(data)) {
        return data.filter(Boolean).map(photo => (
            typeof photo === "string" ? { url: resolvePhotoUrl(photo), thumb_url: resolvePhotoUrl(photo) } : photo
        ));
    }
    if (Array.isArray(data.photos) && data.photos.length > 0) {
        return data.photos.filter(Boolean);
    }
    const legacy = resolvePhotoUrl(data.photo_path_thumbnail);
    return legacy ? [{ url: legacy, thumb_url: legacy }] : [];
}

/**
 * Ouvre une visionneuse plein écran. Un seul overlay à la fois.
 */
export function openPhotoLightbox(photos, startIndex = 0) {
    const list = (photos || []).filter(Boolean);
    if (list.length === 0) return;
    document.getElementById("vi-photo-lightbox")?.remove();

    let current = Math.max(0, Math.min(startIndex, list.length - 1));
    const overlay = document.createElement("div");
    overlay.id = "vi-photo-lightbox";
    overlay.className = "vi-lightbox";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");

    const closeButton = document.createElement("button");
    closeButton.type = "button";
    closeButton.className = "vi-lightbox-close";
    closeButton.setAttribute("aria-label", "Fermer");
    closeButton.textContent = "✕";

    const image = document.createElement("img");
    image.className = "vi-lightbox-image";
    image.alt = "Photo du signalement";

    const counter = document.createElement("div");
    counter.className = "vi-lightbox-counter";

    const prevButton = document.createElement("button");
    prevButton.type = "button";
    prevButton.className = "vi-lightbox-nav vi-lightbox-prev";
    prevButton.setAttribute("aria-label", "Photo précédente");
    prevButton.textContent = "‹";

    const nextButton = document.createElement("button");
    nextButton.type = "button";
    nextButton.className = "vi-lightbox-nav vi-lightbox-next";
    nextButton.setAttribute("aria-label", "Photo suivante");
    nextButton.textContent = "›";

    overlay.append(image, counter, closeButton);
    if (list.length > 1) overlay.append(prevButton, nextButton);
    document.body.appendChild(overlay);

    const render = () => {
        image.src = photoFullUrl(list[current]) || "";
        counter.textContent = list.length > 1 ? `${current + 1} / ${list.length}` : "";
        prevButton.disabled = current === 0;
        nextButton.disabled = current === list.length - 1;
    };
    const close = () => {
        document.removeEventListener("keydown", onKeyDown);
        overlay.remove();
    };
    const go = (delta) => {
        const next = current + delta;
        if (next < 0 || next >= list.length) return;
        current = next;
        render();
    };
    const onKeyDown = (event) => {
        if (event.key === "Escape") close();
        else if (event.key === "ArrowLeft") go(-1);
        else if (event.key === "ArrowRight") go(1);
    };

    closeButton.addEventListener("click", (event) => { event.stopPropagation(); close(); });
    prevButton.addEventListener("click", (event) => { event.stopPropagation(); go(-1); });
    nextButton.addEventListener("click", (event) => { event.stopPropagation(); go(1); });
    overlay.addEventListener("click", (event) => { if (event.target === overlay) close(); });
    document.addEventListener("keydown", onKeyDown);

    // Balayage tactile sur mobile.
    let touchStartX = null;
    overlay.addEventListener("touchstart", (event) => {
        touchStartX = event.touches[0]?.clientX ?? null;
    }, { passive: true });
    overlay.addEventListener("touchend", (event) => {
        if (touchStartX === null) return;
        const deltaX = (event.changedTouches[0]?.clientX ?? touchStartX) - touchStartX;
        touchStartX = null;
        if (Math.abs(deltaX) > 40) go(deltaX < 0 ? 1 : -1);
    }, { passive: true });

    render();
}

export default class ViPhotoGallery extends HTMLElement {
    constructor() {
        super();
        this._photos = null;
    }

    set photos(value) {
        this._photos = normalizePhotos(value);
        if (this.isConnected) this.render();
    }

    get photos() {
        if (this._photos === null) {
            try {
                this._photos = normalizePhotos(JSON.parse(this.getAttribute("photos") || "[]"));
            } catch (_) {
                this._photos = [];
            }
        }
        return this._photos;
    }

    connectedCallback() {
        if (this._photos === null) {
            // Force la lecture de l'attribut JSON éventuel.
            void this.photos;
        }
        this.render();
    }

    render() {
        const photos = this.photos;
        this.innerHTML = "";
        if (!photos || photos.length === 0) {
            this.hidden = true;
            return;
        }
        this.hidden = false;

        const strip = document.createElement("div");
        strip.className = "vi-photo-strip";

        photos.forEach((photo, index) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "vi-photo-thumb";
            button.setAttribute("aria-label", `Voir la photo ${index + 1}`);
            const img = document.createElement("img");
            img.src = photoThumbUrl(photo) || "";
            img.alt = "Photo du signalement";
            img.loading = "lazy";
            button.appendChild(img);
            button.addEventListener("click", (event) => {
                event.stopPropagation();
                openPhotoLightbox(photos, index);
            });
            strip.appendChild(button);
        });

        if (photos.length > 1) {
            const badge = document.createElement("span");
            badge.className = "vi-photo-count";
            badge.textContent = `${photos.length} photos`;
            this.append(strip, badge);
        } else {
            this.append(strip);
        }
    }
}

customElements.define("vi-photo-gallery", ViPhotoGallery);
