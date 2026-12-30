// Sélecteur de photos multiples avec aperçus et compression côté navigateur.
// Les fichiers non décodables par le navigateur (HEIC…) sont envoyés tels
// quels et traités par le serveur.

const MAX_SIDE = 2048;
const JPEG_QUALITY = 0.85;
const DECODABLE_TYPES = new Set([
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/bmp",
    "image/gif",
]);

function parseTiffOrientation(view, tiffStart) {
    if (tiffStart + 8 > view.byteLength) return 1;
    const byteOrder = view.getUint16(tiffStart);
    const littleEndian = byteOrder === 0x4949;
    if (!littleEndian && byteOrder !== 0x4d4d) return 1;
    if (view.getUint16(tiffStart + 2, littleEndian) !== 42) return 1;
    const ifd = tiffStart + view.getUint32(tiffStart + 4, littleEndian);
    if (ifd + 2 > view.byteLength) return 1;
    const count = view.getUint16(ifd, littleEndian);
    for (let i = 0; i < count; i++) {
        const entry = ifd + 2 + i * 12;
        if (entry + 12 > view.byteLength) break;
        if (view.getUint16(entry, littleEndian) === 0x0112) {
            const value = view.getUint16(entry + 8, littleEndian);
            return value >= 1 && value <= 8 ? value : 1;
        }
    }
    return 1;
}

/**
 * Lit l'orientation EXIF d'un JPEG. Retourne 1 si absente ou illisible.
 */
async function jpegOrientation(file) {
    if (file.type !== "image/jpeg" && !/\.jpe?g$/i.test(file.name || "")) return 1;
    try {
        const buffer = await file.slice(0, 256 * 1024).arrayBuffer();
        const view = new DataView(buffer);
        if (view.byteLength < 4 || view.getUint16(0) !== 0xffd8) return 1;
        let offset = 2;
        while (offset + 4 <= view.byteLength) {
            if (view.getUint8(offset) !== 0xff) {
                offset++;
                continue;
            }
            let marker = view.getUint8(offset + 1);
            while (marker === 0xff) {
                offset++;
                marker = view.getUint8(offset + 1);
            }
            if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) {
                offset += 2;
                continue;
            }
            if (marker === 0xda || marker === 0xd9) break;
            if (offset + 4 > view.byteLength) break;
            const length = view.getUint16(offset + 2);
            const segmentStart = offset + 4;
            if (marker === 0xe1 && length >= 8 && segmentStart + 6 <= view.byteLength) {
                const isExif = view.getUint8(segmentStart) === 0x45
                    && view.getUint8(segmentStart + 1) === 0x78
                    && view.getUint8(segmentStart + 2) === 0x69
                    && view.getUint8(segmentStart + 3) === 0x66
                    && view.getUint8(segmentStart + 4) === 0x00
                    && view.getUint8(segmentStart + 5) === 0x00;
                if (isExif) {
                    return parseTiffOrientation(view, segmentStart + 6);
                }
            }
            offset += 2 + length;
        }
    } catch (_) {
        // Lecture impossible : on laisse le serveur traiter le fichier.
    }
    return 1;
}

async function compressImageFile(file) {
    if (!file) return null;
    if (!file.type.startsWith("image/")) return null;
    if (!DECODABLE_TYPES.has(file.type)) return file;

    // Ne jamais ré-encoder une image JPEG dont l'orientation EXIF n'est pas
    // neutre : le canvas produirait une image redressée de travers ou sans
    // EXIF. Le serveur applique l'orientation à partir du fichier original.
    if (await jpegOrientation(file) !== 1) {
        return file;
    }

    try {
        const bitmap = await createImageBitmap(file, { imageOrientation: "from-image" });
        const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height));
        if (scale === 1 && file.size <= 1024 * 1024) {
            bitmap.close?.();
            return file;
        }
        const width = Math.max(1, Math.round(bitmap.width * scale));
        const height = Math.max(1, Math.round(bitmap.height * scale));
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        const context = canvas.getContext("2d");
        context.fillStyle = "#ffffff";
        context.fillRect(0, 0, width, height);
        context.drawImage(bitmap, 0, 0, width, height);
        bitmap.close?.();
        const blob = await new Promise(resolve => canvas.toBlob(resolve, "image/jpeg", JPEG_QUALITY));
        if (!blob) return file;
        const name = (file.name || "photo").replace(/\.[^.]+$/, "") + ".jpg";
        return new File([blob], name, { type: "image/jpeg" });
    } catch (_) {
        // Décodage impossible (format exotique, navigateur ancien) : le serveur
        // s'en charge.
        return file;
    }
}

export default class PhotoPicker {
    constructor(container, options = {}) {
        this.container = container;
        this.max = options.max || 8;
        this.fieldName = options.fieldName || "photos";
        this.items = [];
        this.onChange = options.onChange || null;
        this.onAddClick = null;
        this._ready = Promise.resolve();

        this.container.innerHTML = "";
        this.container.classList.add("vi-photo-picker");

        this.input = document.createElement("input");
        this.input.type = "file";
        this.input.accept = "image/*";
        this.input.multiple = true;
        this.input.style.display = "none";
        this.input.addEventListener("change", () => {
            const files = Array.from(this.input.files || []);
            this.input.value = "";
            this._ready = this._ready.then(() => this.addFiles(files));
        });

        this.addButton = document.createElement("button");
        this.addButton.type = "button";
        this.addButton.className = "vi-photo-add";
        this.addButton.addEventListener("click", (event) => {
            if (this.onAddClick) {
                this.onAddClick(event);
                return;
            }
            this.open();
        });

        this.countLabel = document.createElement("span");
        this.countLabel.className = "vi-photo-add-count";
        this.addButton.appendChild(document.createTextNode("Ajouter des photos "));
        this.addButton.appendChild(this.countLabel);

        this.preview = document.createElement("div");
        this.preview.className = "vi-photo-previews";

        this.container.append(this.input, this.addButton, this.preview);
        this.render();
    }

    open(options = {}) {
        if (options.capture) {
            this.input.setAttribute("capture", options.capture);
        } else {
            this.input.removeAttribute("capture");
        }
        this.input.click();
    }

    async addFiles(files) {
        const accepted = files.slice(0, Math.max(0, this.max - this.items.length));
        for (const file of accepted) {
            const prepared = await compressImageFile(file);
            if (!prepared) continue;
            const url = URL.createObjectURL(prepared);
            this.items.push({ file: prepared, url });
        }
        this.render();
        this.onChange?.(this.items);
    }

    remove(index) {
        const [removed] = this.items.splice(index, 1);
        if (removed?.url) URL.revokeObjectURL(removed.url);
        this.render();
        this.onChange?.(this.items);
    }

    clear() {
        for (const item of this.items) URL.revokeObjectURL(item.url);
        this.items = [];
        this.render();
        this.onChange?.(this.items);
    }

    async appendTo(formData) {
        await this._ready;
        for (const item of this.items) {
            formData.append(this.fieldName, item.file, item.file.name || "photo.jpg");
        }
    }

    render() {
        this.countLabel.textContent = `(${this.items.length}/${this.max})`;
        this.addButton.disabled = this.items.length >= this.max;
        this.preview.innerHTML = "";
        this.items.forEach((item, index) => {
            const wrapper = document.createElement("div");
            wrapper.className = "vi-photo-preview";
            const img = document.createElement("img");
            img.src = item.url;
            img.alt = "Aperçu de la photo";
            const remove = document.createElement("button");
            remove.type = "button";
            remove.className = "vi-photo-remove";
            remove.setAttribute("aria-label", "Retirer la photo");
            remove.textContent = "✕";
            remove.addEventListener("click", () => this.remove(index));
            wrapper.append(img, remove);
            this.preview.appendChild(wrapper);
        });
        this.preview.hidden = this.items.length === 0;
    }
}
