import { useMemo, useState } from 'react';
import { Input } from '@/components/ui/input';
import { Status } from '@/components/Status';
import type { DataPosture } from '@/lib/registry';

export interface CatalogItem {
  id: string;
  name: string;
  tagline: string;
  license: string;
  categories: string[];
  alternative_to: string[];
  data: DataPosture;
  href: string;
}

export function Catalog({ items, suggestHref }: { items: CatalogItem[]; suggestHref: string }) {
  const [q, setQ] = useState('');
  const [cat, setCat] = useState<string | null>(null);
  const categories = useMemo(() => [...new Set(items.flatMap((i) => i.categories))].sort(), [items]);

  const shown = items.filter((i) => {
    if (cat && !i.categories.includes(cat)) return false;
    const hay = [i.name, i.tagline, i.license, ...i.categories, ...i.alternative_to].join(' ').toLowerCase();
    return q.trim().split(/\s+/).every((w) => hay.includes(w.toLowerCase()));
  });

  return (
    <div>
      <div className="flex flex-col gap-4 sm:flex-row sm:items-center">
        <label className="sr-only" htmlFor="catalog-search">Search the catalog</label>
        <Input
          id="catalog-search"
          type="search"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="Search: analytics, password, Google Analytics…"
          className="h-11 max-w-md border-foreground bg-transparent px-3 text-[15px] md:text-[15px] dark:bg-transparent"
        />
        <div className="flex flex-wrap gap-2" role="group" aria-label="Filter by category">
          {[null, ...categories].map((c) => (
            <button
              key={c ?? 'all'}
              type="button"
              aria-pressed={cat === c}
              onClick={() => setCat(c)}
              className="h-11 border border-foreground px-3 font-mono text-[11px] uppercase hover:bg-foreground hover:text-background aria-pressed:bg-foreground aria-pressed:text-background"
            >
              {c ?? 'All'}
            </button>
          ))}
        </div>
      </div>

      <p className="mt-4 font-mono text-[11px] uppercase text-muted-foreground" aria-live="polite">
        {shown.length} of {items.length} listings
      </p>

      {shown.length === 0 ? (
        <div className="mt-6 border border-dashed border-foreground p-8">
          <p className="text-[17px]">Nothing matches that yet.</p>
          <p className="mt-2 text-[15px] text-muted-foreground">
            Know a free tool that belongs here? <a className="underline underline-offset-4 text-foreground" href={suggestHref}>Suggest it</a>.
          </p>
        </div>
      ) : (
        <ul className="mt-6 grid border-t border-l border-foreground sm:grid-cols-2 lg:grid-cols-3">
          {shown.map((i) => (
            <li key={i.id} className="border-r border-b border-foreground">
              <a href={i.href} className="group flex h-full flex-col gap-3 p-6 outline-none hover:bg-foreground hover:text-background focus-visible:bg-foreground focus-visible:text-background">
                <span className="font-mono text-[22px] leading-none">{i.name}</span>
                <span className="text-[15px] leading-snug">{i.tagline}</span>
                {i.alternative_to.length > 0 && (
                  <span className="text-[13px] opacity-75">Instead of {i.alternative_to.join(', ')}</span>
                )}
                <span className="mt-auto flex flex-wrap items-center gap-x-4 gap-y-2 pt-3">
                  <Status data={i.data} />
                  <span className="font-mono text-[11px] uppercase opacity-75">{i.license}</span>
                </span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
