import type { CatalogItem } from '../components/Catalog';
import { href, type Listing } from './registry';
import { kindsOf } from './kinds';

/** The slice of a listing a catalog card needs. */
export function toItem(l: Listing): CatalogItem {
  return {
    id: l.id, name: l.name, tagline: l.tagline, license: l.license, categories: l.categories,
    alternative_to: l.alternative_to, data: l.charter.data, href: href(`/tools/${l.id}/`),
    kinds: kindsOf(l.access, l.categories),
  };
}
