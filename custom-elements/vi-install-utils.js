// Utilitaires partagés pour l'installation de la PWA (Android, iOS, desktop).

const IN_APP_BROWSER_RE =
  /FBAN|FBAV|FB_IAB|Instagram|Messenger|MicroMessenger|Line\/|TikTok|Snapchat|LinkedInApp|Twitter|; wv\)/i;

const IOS_OTHER_BROWSER_RE = /CriOS|FxiOS|EdgiOS|OPiOS|GSA\/|DuckDuckGo/i;

export function isStandalone() {
  const standaloneMedia = [
    '(display-mode: standalone)',
    '(display-mode: fullscreen)',
    '(display-mode: minimal-ui)',
  ].some((query) => window.matchMedia && window.matchMedia(query).matches);

  return (
    standaloneMedia ||
    window.navigator.standalone === true ||
    document.referrer.startsWith('android-app://')
  );
}

export function detectPlatform() {
  const ua = navigator.userAgent || navigator.vendor || window.opera || '';
  const isPadOs = navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1;

  if (/iPad|iPhone|iPod/.test(ua) || isPadOs) {
    const inApp = IN_APP_BROWSER_RE.test(ua);
    const otherBrowser = IOS_OTHER_BROWSER_RE.test(ua);
    return {
      os: 'ios',
      inApp,
      isSafari: !inApp && !otherBrowser,
    };
  }

  if (/android/i.test(ua)) {
    return {
      os: 'android',
      inApp: IN_APP_BROWSER_RE.test(ua),
      isSafari: false,
    };
  }

  return { os: 'other', inApp: false, isSafari: false };
}

export function hasNativeInstallPrompt() {
  return Boolean(window.__viInstallPrompt) && !isStandalone();
}

// Met à jour l'URL sans navigation, sauf pendant que l'invite d'installation
// native est ouverte : sur Android, Chrome ferme sa feuille d'installation sur
// toute navigation (même un simple history.replaceState).
export function replaceState(url) {
  if (window.__viInstallPromptActive) {
    window.__viDeferredReplaceStates = window.__viDeferredReplaceStates || [];
    window.__viDeferredReplaceStates.push(url);
    return;
  }
  window.history.replaceState({}, '', url);
}

export function setInstallPromptActive(active) {
  window.__viInstallPromptActive = Boolean(active);
  if (!active && window.__viDeferredReplaceStates && window.__viDeferredReplaceStates.length) {
    clearTimeout(window.__viDeferredFlushTimer);
    window.__viDeferredFlushTimer = setTimeout(() => {
      if (window.__viInstallPromptActive) return;
      const urls = window.__viDeferredReplaceStates.splice(0);
      for (const url of urls) {
        window.history.replaceState({}, '', url);
      }
    }, 1500);
  }
}

export async function copyText(text) {
  if (navigator.clipboard && window.isSecureContext) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (error) {
      // On retombe sur la méthode historique ci-dessous.
    }
  }

  const textarea = document.createElement('textarea');
  textarea.value = text;
  textarea.setAttribute('readonly', '');
  textarea.style.position = 'fixed';
  textarea.style.opacity = '0';
  document.body.appendChild(textarea);
  textarea.select();
  let copied = false;
  try {
    copied = document.execCommand('copy');
  } catch (error) {
    copied = false;
  }
  textarea.remove();
  return copied;
}

// Branche le bouton « Copier le lien » d'un dialogue d'installation.
export function setupCopyLinkButton(button) {
  if (!button) return;
  const initialLabel = button.textContent;
  button.addEventListener('click', async () => {
    const copied = await copyText(window.location.href);
    button.textContent = copied ? 'Lien copié' : 'Copie impossible';
    setTimeout(() => {
      button.textContent = initialLabel;
    }, 2000);
  });
}
