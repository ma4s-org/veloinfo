import { detectPlatform, setupCopyLinkButton } from '/custom-elements/vi-install-utils.js';

let html = String.raw;

class veloinfoInstallAndroid extends HTMLElement {
    static observedAttributes = ['open'];

    constructor() {
        super();
        this.innerHTML = html`
            <style>
                .install-dialog {
                    max-width: 400px;
                }
                .install-dialog img {
                    width: 8em;
                    display: block;
                    margin: 0.75em auto;
                }
                .install-dialog .install-steps p {
                    margin-bottom: 0.5em;
                    line-height: 1.35;
                }
            </style>
            <md-dialog class="install-dialog" id="android-install-dialog">
                <div slot="headline">Installer Véloinfo sur Android</div>
                <div slot="content">
                    <div id="android-manual-steps" class="install-steps">
                        <p>1. Touchez le menu <strong>⋮</strong> de votre navigateur.</p>
                        <p>2. Touchez <strong>Installer l'application</strong> ou <strong>Ajouter à l'écran d'accueil</strong>.</p>
                        <p>3. Confirmez l'installation.</p>
                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                            Si l'option n'apparaît pas, ouvrez veloinfo.quebec dans Chrome.
                        </p>
                    </div>
                    <div id="android-in-app" style="display: none;">
                        <p>
                            Vous êtes dans un navigateur intégré à une application, qui ne permet pas
                            d'installer Véloinfo.
                        </p>
                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                            Copiez le lien et ouvrez-le dans Chrome pour installer l'application.
                        </p>
                        <md-outlined-button id="android-copy-link" style="margin-top: 0.5rem;">
                            Copier le lien
                        </md-outlined-button>
                    </div>
                </div>
                <div slot="actions">
                    <md-button id="close-button">Fermer</md-button>
                </div>
            </md-dialog>
        `;

        this.dialog = this.querySelector('#android-install-dialog');
        this.closeButton = this.querySelector('#close-button');

        this.closeButton.addEventListener('click', () => {
            this.removeAttribute('open');
        });
        // Fermeture par le voile ou le bouton retour : synchroniser l'attribut
        // du composant pour que le dialogue puisse être rouvert.
        this.dialog.addEventListener('closed', () => {
            if (this.hasAttribute('open')) {
                this.removeAttribute('open');
            }
        });
        setupCopyLinkButton(this.querySelector('#android-copy-link'));
    }

    connectedCallback() {
        this.updateContent();
    }

    updateContent() {
        const platform = detectPlatform();
        const manualSteps = this.querySelector('#android-manual-steps');
        const inApp = this.querySelector('#android-in-app');
        if (!manualSteps || !inApp) return;

        const showInApp = platform.inApp;
        manualSteps.style.display = showInApp ? 'none' : 'block';
        inApp.style.display = showInApp ? 'block' : 'none';
    }

    attributeChangedCallback(name, oldValue, newValue) {
        if (name === 'open') {
            if (newValue === 'true') {
                this.updateContent();
                this.dialog.setAttribute('open', 'true');
            } else {
                this.dialog.removeAttribute('open');
            }
        }
    }
}

customElements.define('vi-install-android', veloinfoInstallAndroid);
