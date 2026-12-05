/**
 * Cloud providers with an OpenCult integration (docs/02-architecture.md §6, spec/providers.md).
 * Each gives one endpoint; "Deploy on <name>" links to it with the registry URL and the listing id.
 * Add yours with a pull request.
 */
export interface Provider {
  name: string;
  /** https URL that takes ?registry=<index.json URL>&listing=<id>. */
  endpoint: string;
}

export const PROVIDERS: Provider[] = [];

export function deployUrl(p: Provider, registry: string, listing: string): string {
  const u = new URL(p.endpoint);
  u.searchParams.set('registry', registry);
  u.searchParams.set('listing', listing);
  return u.toString();
}
