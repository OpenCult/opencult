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
  access: { type: string; file?: string }[];
  charter: { cost: string; data: DataPosture; notes?: string };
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

/** What the data badge says, in plain words (charter section 2). */
export const POSTURE: Record<DataPosture, { label: string; detail: string; square: 'checked' | 'unreviewed' }> = {
  'no-data': { label: 'Keeps nothing', detail: 'Collects nothing. Runs on your machine or server.', square: 'checked' },
  'opt-in': { label: 'Asks first', detail: 'Collects only after you agree. Telemetry is off by default.', square: 'checked' },
  disclosed: { label: 'Says what it keeps', detail: 'Collects what it needs to run, says exactly what, and never sells or shares it.', square: 'checked' },
  unreviewed: { label: 'Not reviewed yet', detail: "We haven't checked what this keeps or sends home.", square: 'unreviewed' },
};

export const link = (v: string | null | undefined) => (v && /^https?:\/\//.test(v) ? v : null);

/** Joins a path onto the configured base (/ on opencult.org, /opencult on github.io). */
export function href(path: string) {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '');
  return `${base}/${path.replace(/^\//, '')}`;
}
