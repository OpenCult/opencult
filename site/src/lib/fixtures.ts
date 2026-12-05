// Dev-only worst-case catalogs for the "Demo / Worst case / Empty / One / 1,000" toggle.
// Values are realistic, or the real limit from crates/opencult-core/src/validate.rs (tagline ≤ 120).
import type { Listing } from './registry';

const base = (o: Partial<Listing> & Pick<Listing, 'id' | 'name' | 'tagline'>): Listing => ({
  description: null, homepage: null, source: null, license: 'MIT', path: o.id, categories: ['tools'],
  alternative_to: [], requires: [], questions: 1, access: [{ type: 'compose', file: 'docker-compose.yml' }],
  charter: { cost: 'free', data: 'unreviewed' }, ...o,
});

const WORST: Listing[] = [
  base({
    id: 'changedetection-io', name: 'changedetection.io',
    // exactly 120 characters, the validator's limit
    tagline: 'Website change detection and monitoring: get an alert when a page, price, stock level or restock status changes online.',
    license: 'Apache-2.0',
    categories: ['monitoring', 'self-hosted-website-change-detection-and-alerting', 'notifications', 'web-scraping', 'automation', 'price-tracking', 'rss', 'productivity', 'devops', 'open-source', 'alerts', 'e-commerce'],
    alternative_to: ['Visualping', 'Distill.io', 'Wachete', 'ChangeTower', 'Fluxguard', 'PageCrawl.io', 'Versionista', 'OnWebChange', 'Sken.io'],
    requires: ['playwright-chrome', 'selenium', 'redis'], questions: 12,
  }),
  base({ id: 'ntfy', name: 'ntfy', tagline: 'Push notifications', license: 'Apache-2.0 OR GPL-2.0-only', categories: ['notifications'], questions: 0 }),
  base({
    id: 'osrm', name: 'Open Source Routing Machine (OSRM backend with OpenStreetMap extracts)',
    tagline: 'Routing engine for shortest paths in road networks', license: '(Apache-2.0 OR MIT) AND BSD-3-Clause',
    categories: ['maps'], homepage: '', source: null, access: [],
    description: 'OSRM computes shortest paths in road networks. '.repeat(40).trim(),
  }),
  base({
    id: 'siyuan', name: '思源笔记 SiYuan', tagline: '隐私优先的个人知识管理系统，支持完全离线使用 · Privacy-first personal knowledge management, fully offline',
    license: 'AGPL-3.0-or-later', categories: ['note-taking', 'knowledge-management'],
    charter: { cost: 'free', data: 'no-data', notes: 'Checked 2026-11-30 against v3.1.12: telemetry is off by default, sync is opt-in and end-to-end encrypted, the desktop build makes no network requests until you sign in. '.repeat(3).trim() },
  }),
  base({ id: 'html-in-data', name: 'Mealie <b>beta</b>', tagline: 'Recipe manager &amp; meal planner — **self-hosted**', categories: ['food'], alternative_to: ['Paprika'] }),
  base({ id: 'plausible-fork', name: 'Plausible', tagline: 'Plausible is an open-source, lightweight, and privacy-friendly web analytics tool', license: 'AGPL-3.0', categories: ['analytics'], charter: { cost: 'free', data: 'opt-in' } }),
  base({
    id: 'immich', name: 'Immich', tagline: 'Photo and video backup from your phone', license: 'AGPL-3.0',
    categories: ['photo-and-video-management'], alternative_to: ['Google Photos'],
    requires: ['postgres', 'redis', 'machine-learning', 'typesense', 'minio', 'clickhouse'], charter: { cost: 'free', data: 'disclosed' },
  }),
  base({ id: 'x', name: 'X', tagline: 'Tiny', categories: ['misc'] }),
];

// ~100 real awesome-selfhosted style areas × 5 forms = 500 distinct categories
const AREAS = ['analytics', 'archiving', 'automation', 'backup', 'blogging', 'bookmarks', 'calendar', 'chat', 'cms', 'code-review', 'communication', 'contacts', 'crm', 'database', 'dashboards', 'dns', 'document-management', 'e-commerce', 'email', 'erp', 'feeds', 'file-sync', 'finance', 'forms', 'forums', 'games', 'genealogy', 'git-hosting', 'health', 'helpdesk', 'home-automation', 'hr', 'identity', 'inventory', 'invoicing', 'iot', 'knowledge-base', 'learning', 'library', 'link-shortener', 'logging', 'mail-server', 'maps', 'media-streaming', 'meetings', 'monitoring', 'music', 'newsletters', 'note-taking', 'office-suite', 'password-manager', 'pastebin', 'photo-galleries', 'podcasts', 'polls', 'printing', 'project-management', 'proxy', 'recipes', 'search', 'security', 'social-network', 'static-sites', 'status-pages', 'surveys', 'task-management', 'ticketing', 'time-tracking', 'translation', 'url-monitoring', 'video-conferencing', 'vpn', 'web-servers', 'wiki', 'workflow', 'ai-assistants', 'speech-to-text', 'ocr', 'pdf-tools', 'image-editing', 'diagramming', 'whiteboard', 'spreadsheets', 'scheduling', 'event-management', 'booking', 'fitness', 'budgeting', 'crypto', 'weather', 'education', 'kanban', 'mind-mapping', 'read-it-later', 'rss-readers', 'file-transfer', 'sms-gateways', 'push-notifications', 'container-management', 'ci-cd'];
const FORMS = (a: string) => [a, `${a}-tools`, `self-hosted-${a}`, `${a}-for-teams`, `mcp-${a}`];
const CATEGORIES = AREAS.flatMap(FORMS);
const NAMES = ['Immich', 'Paperless-ngx', 'Jellyfin', 'Nextcloud', 'Gitea', 'Forgejo', 'Vaultwarden', 'Mealie', 'Kavita', 'Navidrome', 'Outline', 'BookStack', 'Wiki.js', 'Mattermost', 'Zulip', 'Matrix Synapse', 'Authentik', 'Keycloak', 'Grafana', 'Prometheus', 'Uptime Kuma', 'changedetection.io', 'Plausible', 'Umami', 'Matomo', 'PostHog', 'Listmonk', 'Ghost', 'WriteFreely', 'Excalidraw', 'Penpot', 'Docmost', 'AppFlowy', 'Focalboard', 'Plane', 'Vikunja', 'Firefly III', 'Actual Budget', 'Invoice Ninja', 'Cal.com'];
const HUGE: Listing[] = Array.from({ length: 1000 }, (_, i) => {
  const name = NAMES[i % NAMES.length] + (i >= NAMES.length ? ` (mirror ${Math.floor(i / NAMES.length)})` : '');
  return base({
    id: `listing-${i}`, name, tagline: WORST[i % WORST.length].tagline,
    categories: [CATEGORIES[i % CATEGORIES.length], CATEGORIES[(i * 7 + 3) % CATEGORIES.length]],
    charter: { cost: 'free', data: (['unreviewed', 'no-data', 'opt-in', 'disclosed'] as const)[i % 4] },
  });
});

export const FIXTURES = { worst: WORST, empty: [] as Listing[], one: [WORST[1]], huge: HUGE };
export type FixtureKind = keyof typeof FIXTURES;
