// The catalog comes from the registry's published index (built by OpenCult/registry CI).
export const REGISTRY_URL = import.meta.env.REGISTRY_URL ?? 'https://opencult.github.io/registry/index.json';
export const REGISTRY_REPO = 'https://github.com/OpenCult/registry';

export type DataPosture = 'no-data' | 'opt-in' | 'disclosed' | 'unreviewed';

export interface Listing {
  id: string;
  name: string;
  tagline: string;
  description: string | null;
  homepage: string | null;
  source?: string | null;
  license: string;
  path: string;
  categories: string[];
  alternative_to: string[];
  requires: string[];
  questions: number;
  access: Access[];
  charter: { cost: string; data: DataPosture; open_core?: boolean; notes?: string };
}

export interface Access {
  type: string;
  file?: string;
  url?: string;
  host?: string;
  label?: string;
  package?: string;
  cask?: boolean;
  command?: string;
  transport?: string;
  repo?: string;
  path?: string;
  assets?: { os: string; arch?: string; url: string; label?: string }[];
}

interface Index { schema: string; listings: Listing[] }

let index: Promise<Index> | undefined;

// Build-time only: a failed fetch fails the build on purpose, so we never publish an empty catalog.
export function getIndex(): Promise<Index> {  index ??= fetch(REGISTRY_URL).then(async (res) => {    if (!res.ok) throw new Error(`registry index: ${res.status} from ${REGISTRY_URL}`);
    const data = (await res.json()) as Index;
    if (data.schema !== 'opencult/index/v0') throw new Error(`registry index: unknown schema ${data.schema}`);
    const empty = !Array.isArray(data.listings) || data.listings.length === 0;
    if (empty) throw new Error(`registry index: no listings at ${REGISTRY_URL}`);
    data.listings.sort((a, b) => a.name.localeCompare(b.name));
    return data;
  });
  return index;
}

/** Every listing a page could be asked for: the real index plus, in dev, all fixtures. */
export async function getAllListings(): Promise<Listing[]> {
  const real = (await getIndex()).listings;
  if (!import.meta.env.DEV) return real;
  const { FIXTURES } = await import('./fixtures');
  const seen = new Map(real.map((l) => [l.id, l]));
  for (const l of Object.values(FIXTURES).flat()) if (!seen.has(l.id)) seen.set(l.id, l);
  return [...seen.values()];
}

/** What the data badge says, in plain words (charter section 2). */
export const POSTURE: Record<DataPosture, { label: string; detail: string; square: 'checked' | 'unreviewed' }> = {
  'no-data': { label: 'Collects no data', detail: 'Nothing is collected or sent anywhere.', square: 'checked' },
  'opt-in': { label: 'Asks before collecting', detail: 'Collects data only after you say yes.', square: 'checked' },
  disclosed: { label: 'Collects only what it needs', detail: 'Collects only the data it needs to run, and lists it.', square: 'checked' },
  unreviewed: { label: 'Not reviewed yet', detail: "We haven't checked what data this collects.", square: 'unreviewed' },
};

/** Attributes for links that leave the site: open in a new tab, without giving that tab window.opener. */
export const EXTERNAL = { target: '_blank', rel: 'noopener noreferrer' } as const;

export const link = (v: string | null | undefined) => (v && /^https?:\/\//.test(v) ? v : null);

/** Joins a path onto the configured base (/ on opencult.org, /opencult on github.io). */
export function href(path: string) {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '');
  return `${base}/${path.replace(/^\//, '')}`;
}
