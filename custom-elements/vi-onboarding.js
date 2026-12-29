import { getViMain } from '/custom-elements/vi-context.js';

let html = String.raw;

const SEEN_KEY = 'vi-map-onboarding-seen';

class ViOnboarding extends HTMLElement {
  constructor() {
    super();
    this._map = null;
    this._onInteraction = null;
    this._onCanvasTouch = null;
    this._onKeydown = null;

    this.innerHTML = html`
      <style>
        vi-onboarding {
          position: fixed;
          top: calc(3.6rem + env(safe-area-inset-top, 0px));
          left: calc(0.75rem + env(safe-area-inset-left, 0px));
          right: calc(3.75rem + env(safe-area-inset-right, 0px));
          z-index: 35;
          display: none;
          max-width: 26rem;
          margin: 0 auto;
          pointer-events: none;
        }

        vi-onboarding.visible {
          display: block;
        }

        vi-onboarding .onboarding-card {
          pointer-events: auto;
          display: flex;
          flex-direction: column;
          gap: 0.5rem;
          padding: 0.75rem 0.875rem;
          border-radius: 0.75rem;
          background-color: var(--vi-surface, #fff);
          color: var(--vi-text, #1f2937);
          border: 1px solid var(--vi-border, rgb(209 213 219));
          box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);
          font-size: 0.82rem;
          line-height: 1.3;
        }

        vi-onboarding .onboarding-header {
          display: flex;
          align-items: flex-start;
          gap: 0.5rem;
        }

        vi-onboarding .onboarding-icon {
          flex-shrink: 0;
          margin-top: 0.05rem;
          font-size: 1.25rem;
          color: var(--vi-link, #1a73e8);
        }

        vi-onboarding .onboarding-title {
          font-weight: 600;
          font-size: 0.9rem;
        }

        vi-onboarding .onboarding-description {
          color: var(--vi-text-muted, #6b7280);
        }

        vi-onboarding .onboarding-actions {
          display: flex;
          align-items: center;
          justify-content: flex-end;
          gap: 0.25rem;
        }

        vi-onboarding .onboarding-action {
          border: none;
          border-radius: 999px;
          padding: 0.4rem 0.8rem;
          font-size: 0.8rem;
          font-weight: 600;
          cursor: pointer;
          white-space: nowrap;
          background-color: var(--md-sys-color-primary, rgb(94 234 212));
          color: var(--md-sys-color-on-primary, rgb(19 105 89));
          -webkit-tap-highlight-color: transparent;
        }

        vi-onboarding .onboarding-close {
          display: flex;
          align-items: center;
          justify-content: center;
          border: none;
          background: transparent;
          color: var(--vi-text-muted, #6b7280);
          cursor: pointer;
          padding: 0.2rem;
          border-radius: 999px;
        }

        vi-onboarding .onboarding-close:hover {
          background-color: var(--vi-surface-2, rgb(0 0 0 / 0.06));
        }
      </style>
      <div class="onboarding-card" role="region" aria-label="Aide à la découverte de la carte">
        <div class="onboarding-header">
          <span class="material-icons onboarding-icon" aria-hidden="true">pan_tool</span>
          <div>
            <div class="onboarding-title">Explorer la carte</div>
            <div class="onboarding-description">
              Glissez et pincez pour zoomer, puis touchez un point pour voir les
              pistes et calculer un itinéraire.
            </div>
          </div>
        </div>
        <div class="onboarding-actions">
          <button type="button" class="onboarding-action" id="onboarding-locate">
            Me localiser
          </button>
          <button type="button" class="onboarding-close" id="onboarding-close" aria-label="Fermer l'aide">
            <span class="material-icons" style="font-size: 1.25rem;">close</span>
          </button>
        </div>
      </div>
    `;

    this.querySelector('#onboarding-close').addEventListener('click', () => this.dismiss());
    this.querySelector('#onboarding-locate').addEventListener('click', () => {
      const viMain = getViMain();
      if (viMain?.locateUser) {
        viMain.locateUser();
      }
      this.dismiss();
    });
  }

  connectedCallback() {
    if (!this.shouldShow()) {
      return;
    }
    if (!navigator.geolocation) {
      this.querySelector('#onboarding-locate')?.remove();
    }

    this.classList.add('visible');
    this._onKeydown = (event) => {
      if (event.key === 'Escape') this.dismiss();
    };
    window.addEventListener('keydown', this._onKeydown);

    // vi-main peut ne pas encore avoir initialisé la carte au moment où ce
    // composant est connecté : on la lie au tour suivant.
    this._bindTimer = setTimeout(() => this.bindMap(), 0);
  }

  disconnectedCallback() {
    clearTimeout(this._bindTimer);
    this.cleanup();
  }

  shouldShow() {
    if (window.matchMedia && !window.matchMedia('(max-width: 768px), (pointer: coarse)').matches) {
      return false;
    }
    try {
      if (localStorage.getItem(SEEN_KEY) === '1') return false;
    } catch (error) {
      // Sans stockage, on montre l'aide : elle reste non bloquante.
    }
    const params = new URLSearchParams(window.location.search);
    if (params.has('start_lng') || params.has('point_lng') || params.has('report')) {
      return false;
    }
    return true;
  }

  bindMap() {
    const map = getViMain()?.map;
    if (!map || this._map) return;
    this._map = map;
    this._onInteraction = () => this.dismiss();
    map.once('dragstart', this._onInteraction);
    map.once('click', this._onInteraction);
    const canvas = map.getCanvas?.();
    if (canvas) {
      this._onCanvasTouch = () => this.dismiss();
      canvas.addEventListener('touchstart', this._onCanvasTouch, {
        passive: true,
        once: true,
      });
    }
  }

  dismiss() {
    try {
      localStorage.setItem(SEEN_KEY, '1');
    } catch (error) {
      // Stockage indisponible : l'aide est simplement masquée.
    }
    this.classList.remove('visible');
    this.cleanup();
  }

  cleanup() {
    if (this._map && this._onInteraction) {
      this._map.off('dragstart', this._onInteraction);
      this._map.off('click', this._onInteraction);
    }
    const canvas = this._map?.getCanvas?.();
    if (canvas && this._onCanvasTouch) {
      canvas.removeEventListener('touchstart', this._onCanvasTouch);
    }
    if (this._onKeydown) {
      window.removeEventListener('keydown', this._onKeydown);
      this._onKeydown = null;
    }
    this._map = null;
    this._onInteraction = null;
    this._onCanvasTouch = null;
  }
}

customElements.define('vi-onboarding', ViOnboarding);
