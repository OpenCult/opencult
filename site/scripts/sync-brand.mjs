// Copies the icon files from ../brand into public/ so there is one source of truth.
import { copyFileSync, mkdirSync } from 'node:fs';
const from = new URL('../../brand/assets/', import.meta.url);
const to = new URL('../public/', import.meta.url);
mkdirSync(to, { recursive: true });
for (const f of ['logo/favicon.svg', 'logo/favicon.ico', 'logo/apple-touch-icon.png', 'logo/icon-192.png', 'logo/icon-512.png', 'social-card.png']) {
  copyFileSync(new URL(f, from), new URL(f.split('/').pop(), to));
}
