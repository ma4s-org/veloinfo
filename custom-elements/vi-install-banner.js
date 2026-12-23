import { detectPlatform, hasNativeInstallPrompt, isStandalone, setInstallPromptActive } from '/custom-elements/vi-install-utils.js';

let html = String.raw;

const DISMISSED_KEY = 'vi-install-banner-dismissed';

class ViInstallBanner extends HTMLElement {
  constructor() {
    super();
    this._mode = null;
    this._timer = null;
    this._shown = false;

    this.innerHTML = html`
      <style>
        vi-install-banner {
          position: fixed;
          left: calc(0.75rem + env(safe-area-inset-left, 0px));
          right: calc(0.75rem + env(safe-area-inset-right, 0px));
          bottom: calc(0.75rem + env(safe-area-inset-bottom, 0px));
          z-index: 40;
          display: none;
          justify-content: center;
          pointer-events: none;
        }

        vi-install-banner .banner {
          pointer-events: auto;
          display: flex;
          align-items: center;
          gap: 0.75rem;
          width: 100%;
          max-width: 30rem;
          padding: 0.875rem 1rem;
          border-radius: 0.75rem;
          background-color: var(--vi-surface, #fff);
          color: var(--vi-text, #1f2937);
          border: 1px solid var(--vi-border, rgb(209 213 219));
          box-shadow: 0 8px 24px rgb(0 0 0 / 0.18);
        }

        vi-install-banner .banner-icon {
          display: flex;
          align-items: center;
          justify-content: center;
          width: 2.75rem;
          height: 2.75rem;
          flex-shrink: 0;
          border-radius: 0.5rem;
          overflow: hidden;
        }

        vi-install-banner .banner-icon img {
          width: 100%;
          height: 100%;
          object-fit: cover;
        }

        vi-install-banner .banner-text {
          flex: 1;
          min-width: 0;
        }

        vi-install-banner .banner-title {
          font-weight: 600;
          font-size: 0.95rem;
          line-height: 1.25;
        }

        vi-install-banner .banner-description {
          font-size: 0.8rem;
          color: var(--vi-text-muted, #6b7280);
          line-height: 1.3;
          margin-top: 0.15rem;
        }

        vi-install-banner .banner-actions {
          display: flex;
          align-items: center;
          gap: 0.25rem;
          flex-shrink: 0;
        }

        vi-install-banner .banner-action {
          border: none;
          border-radius: 999px;
          padding: 0.5rem 0.875rem;
          font-size: 0.875rem;
          font-weight: 600;
          cursor: pointer;
          background-color: var(--md-sys-color-primary, #0d9488);
          color: #fff;
          white-space: nowrap;
        }

        vi-install-banner .banner-close {
          display: flex;
          align-items: center;
          justify-content: center;
          border: none;
          background: transparent;
          color: var(--vi-text-muted, #6b7280);
          cursor: pointer;
          padding: 0.25rem;
          border-radius: 999px;
        }

        vi-install-banner .banner-close:hover {
          background-color: var(--vi-surface-2, rgb(0 0 0 / 0.06));
        }
      </style>
      <div class="banner" role="dialog" aria-label="Installer Véloinfo">
        <div class="banner-icon">
          <img src="/pub/icon-192.png" alt="">
        </div>
        <div class="banner-text">
          <div class="banner-title">Installer Véloinfo</div>
          <div class="banner-description" id="banner-description">
            Ajoutez l'application à votre écran d'accueil.
          </div>
        </div>
        <div class="banner-actions">
          <button type="button" class="banner-action" id="banner-action">Installer</button>
          <button type="button" class="banner-close" id="banner-close" aria-label="Fermer">
            <span class="material-icons" style="font-size: 1.25rem;">close</span>
          </button>
        </div>
      </div>
    `;

    this.querySelector('#banner-close').addEventListener('click', () => this.dismiss());
    this.querySelector('#banner-action').addEventListener('click', () => this.activate());
  }

  connectedCallback() {
    this._onPromptAvailable = () => this.scheduleShow(500);
    this._onAppInstalled = () => this.hide();
    window.addEventListener('vi-install-prompt-available', this._onPromptAvailable);
    window.addEventListener('vi-app-installed', this._onAppInstalled);
    this.scheduleShow(2000);
  }

  disconnectedCallback() {
    if (this._timer) {
      clearTimeout(this._timer);
      this._timer = null;
    }
    window.removeEventListener('vi-install-prompt-available', this._onPromptAvailable);
    window.removeEventListener('vi-app-installed', this._onAppInstalled);
  }

  isDismissed() {
    try {
      // Masquage pour la session seulement : le bandeau doit réapparaître à la
      // prochaine ouverture de l'application tant qu'elle n'est pas installée.
      return sessionStorage.getItem(DISMISSED_KEY) === '1';
    } catch (error) {
      return false;
    }
  }

  dismiss() {
    try {
      sessionStorage.setItem(DISMISSED_KEY, '1');
    } catch (error) {
      // Stockage indisponible : le bannière est simplement masquée pour la session.
    }
    this.hide();
  }

  hide() {
    this.style.display = 'none';
    this._shown = false;
  }

  scheduleShow(delay) {
    if (this._timer) {
      clearTimeout(this._timer);
    }
    this._timer = setTimeout(() => {
      this._timer = null;
      this.refresh();
    }, delay);
  }

  determineMode() {
    if (isStandalone() || this.isDismissed()) {
      return null;
    }

    if (hasNativeInstallPrompt()) {
      return 'native';
    }

    const platform = detectPlatform();
    if (platform.os === 'ios' && platform.isSafari) {
      return 'ios';
    }

    return null;
  }

  refresh() {
    const mode = this.determineMode();
    this._mode = mode;

    if (!mode) {
      this.hide();
      return;
    }

    const description = this.querySelector('#banner-description');
    const action = this.querySelector('#banner-action');

    if (mode === 'native') {
      description.textContent =
        "Ajoutez l'application à votre écran d'accueil pour y accéder rapidement.";
      action.textContent = "Ajouter l'application";
    } else {
      description.textContent =
        "Ajoutez Véloinfo à l'écran d'accueil pour l'ouvrir en plein écran.";
      action.textContent = 'Comment faire ?';
    }

    this.style.display = 'flex';
    this._shown = true;
  }

  async activate() {
    if (this._mode === 'native' && window.__viInstallPrompt) {
      const promptEvent = window.__viInstallPrompt;
      window.__viInstallPrompt = null;
      setInstallPromptActive(true);
      try {
        promptEvent.prompt();
        const choice = await promptEvent.userChoice;
        if (choice && choice.outcome === 'accepted') {
          this.hide();
        } else {
          this.scheduleShow(0);
        }
      } catch (error) {
        this.hide();
      } finally {
        setInstallPromptActive(false);
      }
      window.dispatchEvent(new Event('vi-install-prompt-used'));
      return;
    }

    if (this._mode === 'ios') {
      window.dispatchEvent(
        new CustomEvent('vi-open-install', { detail: { platform: 'ios' } })
      );
    }
  }
}

customElements.define('vi-install-banner', ViInstallBanner);
