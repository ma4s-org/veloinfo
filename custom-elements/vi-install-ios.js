import { detectPlatform, setupCopyLinkButton } from '/custom-elements/vi-install-utils.js';

let html = String.raw;

class veloinfoInstallIos extends HTMLElement {
    static observedAttributes = ['open'];

    constructor() {
        super();
        this.innerHTML = html`
            <style>
                .install-dialog {
                    max-width: 400px;
                }
                .install-dialog img {
                    max-width: 100%;
                    width: 12em;
                    margin: 0.75em 0 1em;
                }
                .install-dialog .install-steps p {
                    margin-bottom: 0.5em;
                    line-height: 1.35;
                }
            </style>
            <md-dialog class="install-dialog" id="ios-install-dialog">
                <div slot="headline">Installer Véloinfo sur iOS</div>
                <div slot="content">
                    <div id="ios-safari-steps" class="install-steps">
                        <p>1. Touchez le bouton <strong>Partager</strong> dans la barre Safari.</p>
                        <img src="/pub/install/ios-share.jpg" alt="Bouton Partager de Safari">
                        <p>2. Faites défiler le menu et touchez <strong>Ajouter à l'écran d'accueil</strong>.</p>
                        <p>3. Touchez <strong>Ajouter</strong>.</p>
                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                            L'installation doit être faite depuis Safari. Une fois installée,
                            Véloinfo s'ouvre en plein écran et peut être utilisée hors ligne.
                        </p>
                    </div>
                    <div id="ios-other-browser" style="display: none;">
                        <p id="ios-other-message"></p>
                        <p style="color: var(--vi-text-muted, #6b7280); font-size: small;">
                            Copiez le lien et ouvrez-le dans Safari pour installer l'application.
                        </p>
                        <md-outlined-button id="ios-copy-link" style="margin-top: 0.5rem;">
                            Copier le lien
                        </md-outlined-button>
                    </div>
                </div>
                <div slot="actions">
                    <md-button id="close-button">Fermer</md-button>
                </div>
            </md-dialog>
        `;

        this.dialog = this.querySelector('#ios-install-dialog');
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
        setupCopyLinkButton(this.querySelector('#ios-copy-link'));
    }

    connectedCallback() {
        this.updateContent();
    }

    updateContent() {
        const platform = detectPlatform();
        const safariSteps = this.querySelector('#ios-safari-steps');
        const otherBrowser = this.querySelector('#ios-other-browser');
        const message = this.querySelector('#ios-other-message');
        if (!safariSteps || !otherBrowser) return;

        if (platform.inApp) {
            safariSteps.style.display = 'none';
            otherBrowser.style.display = 'block';
            message.textContent =
                'Vous êtes dans un navigateur intégré à une application (Facebook, Instagram, etc.), ' +
                "qui ne permet pas d'installer l'application.";
        } else if (platform.os === 'ios' && !platform.isSafari) {
            safariSteps.style.display = 'none';
            otherBrowser.style.display = 'block';
            message.textContent =
                "Pour installer l'application sur votre iPhone ou iPad, ouvrez ce site dans Safari.";
        } else {
            safariSteps.style.display = 'block';
            otherBrowser.style.display = 'none';
        }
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

customElements.define('vi-install-ios', veloinfoInstallIos);
