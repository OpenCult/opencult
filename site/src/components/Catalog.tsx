import { useMemo, useState } from 'react';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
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

/** Categories shown as buttons; the rest go in the "More" menu. */
const TOP_CATEGORIES = 10;
/** Cards rendered at first, and added per "Show more". */
const PAGE = 60;
/** Alternatives named on a card before "+N more". */
const ALTERNATIVES = 3;

const num = new Intl.NumberFormat('en');
const plural = new Intl.PluralRules('en');
const listings = (n: number) => `${num.format(n)} ${plural.select(n) === 'one' ? 'listing' : 'listings'}`;

const chip =
  'h-11 max-w-[16rem] truncate whitespace-nowrap border border-foreground px-3 font-mono text-[11px] uppercase hover:bg-foreground hover:text-background focus-visible:bg-foreground focus-visible:text-background aria-pressed:bg-foreground aria-pressed:text-background';

export function Catalog({ items, suggestHref }: { items: CatalogItem[]; suggestHref: string }) {
  const [q, setQ] = useState('');
  const [cat, setCat] = useState<string | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const [moreOpen, setMoreOpen] = useState(false);

  // Most-used categories first, so the buttons cover most listings.
  const ranked = useMemo(() => {
    const count = new Map<string, number>();
    for (const i of items) for (const c of i.categories) count.set(c, (count.get(c) ?? 0) + 1);
    return [...count].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  }, [items]);
  const top = ranked.slice(0, TOP_CATEGORIES).map(([c]) => c);
  const rest = ranked.slice(TOP_CATEGORIES);
  const pickedFromRest = cat !== null && !top.includes(cat);

  const choose = (c: string | null) => { setCat(c); setLimit(PAGE); setMoreOpen(false); };

  const words = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const matches = items.filter((i) => {
    if (cat && !i.categories.includes(cat)) return false;
    const hay = [i.name, i.tagline, i.license, ...i.categories, ...i.alternative_to].join(' ').toLowerCase();
    return words.every((w) => hay.includes(w));
  });
  const shown = matches.slice(0, limit);

  if (items.length === 0) {
    return (
      <div className="border border-dashed border-foreground p-8">
        <p className="text-[17px]">No listings yet.</p>
        <p className="mt-2 text-[15px]"><a className="underline underline-offset-4" href={suggestHref}>Suggest a tool</a></p>
      </div>
    );
  }

  return (
    <div>
      <div className="flex flex-col gap-4 sm:flex-row sm:items-start">
        <label className="sr-only" htmlFor="catalog-search">Search the catalog</label>
        <Input
          id="catalog-search"
          type="search"
          value={q}
          onChange={(e) => { setQ(e.target.value); setLimit(PAGE); }}
          placeholder="Search: analytics, password, Google Analytics…"
          className="h-11 max-w-md shrink-0 border-foreground bg-transparent px-3 text-[15px] sm:w-80 md:text-[15px] dark:bg-transparent"
        />
        <div className="flex min-w-0 flex-wrap gap-2" role="group" aria-label="Filter by category">
          <button type="button" aria-pressed={cat === null} onClick={() => choose(null)} className={chip}>All</button>
          {top.map((c) => (
            <button key={c} type="button" title={c} aria-pressed={cat === c} onClick={() => choose(c)} className={chip}>{c}</button>
          ))}
          {pickedFromRest && (
            <button type="button" title={cat!} aria-pressed onClick={() => choose(null)} className={chip}>{cat}</button>
          )}
          {rest.length > 0 && (
            <Popover open={moreOpen} onOpenChange={setMoreOpen}>
              <PopoverTrigger asChild>
                <button type="button" className={chip}>More ({num.format(rest.length)})</button>
              </PopoverTrigger>
              <PopoverContent align="start" className="w-72 rounded-none border border-foreground p-0">
                <Command>
                  <CommandInput placeholder="Find a category" />
                  <CommandList>
                    <CommandEmpty>No category found.</CommandEmpty>
                    {rest.map(([c, n]) => (
                      <CommandItem key={c} value={c} onSelect={() => choose(c)} className="rounded-none font-mono text-[11px] uppercase">
                        <span className="min-w-0 flex-1 truncate">{c}</span>
                        <span className="text-muted-foreground">{num.format(n)}</span>
                      </CommandItem>
                    ))}
                  </CommandList>
                </Command>
              </PopoverContent>
            </Popover>
          )}
        </div>
      </div>

      <p className="mt-4 font-mono text-[11px] uppercase text-muted-foreground" aria-live="polite">
        {matches.length === items.length ? listings(items.length) : `${num.format(matches.length)} of ${listings(items.length)}`}
      </p>

      {matches.length === 0 ? (
        <div className="mt-6 border border-dashed border-foreground p-8">
          <p className="text-[17px]">Nothing matches.</p>
          <p className="mt-2 text-[15px]"><a className="underline underline-offset-4" href={suggestHref}>Suggest a tool</a></p>
        </div>
      ) : (
        <>
          <ul className="mt-6 grid border-t border-l border-foreground sm:grid-cols-2 lg:grid-cols-3">
            {shown.map((i) => {
              const extra = i.alternative_to.length - ALTERNATIVES;
              return (
                <li key={i.id} className="min-w-0 border-r border-b border-foreground">
                  <a href={i.href} className="group flex h-full flex-col gap-3 p-6 outline-none hover:bg-foreground hover:text-background focus-visible:bg-foreground focus-visible:text-background">
                    <span className="line-clamp-2 font-mono text-[22px] leading-tight [overflow-wrap:anywhere]" title={i.name}>{i.name}</span>
                    <span className="text-[15px] leading-snug">{i.tagline}</span>
                    {i.alternative_to.length > 0 && (
                      <span className="text-[13px] opacity-75">
                        Instead of {i.alternative_to.slice(0, ALTERNATIVES).join(', ')}{extra > 0 && ` +${extra} more`}
                      </span>
                    )}
                    <span className="mt-auto flex flex-wrap items-center gap-x-4 gap-y-2 pt-3">
                      <Status data={i.data} />
                      <span className="font-mono text-[11px] uppercase opacity-75">{i.license}</span>
                    </span>
                  </a>
                </li>
              );
            })}
          </ul>
          {matches.length > shown.length && (
            <button
              type="button"
              onClick={() => setLimit((n) => n + PAGE)}
              className="mt-6 h-11 border border-foreground px-4 font-mono text-[11px] uppercase hover:bg-foreground hover:text-background focus-visible:bg-foreground focus-visible:text-background"
            >
              Show {num.format(Math.min(PAGE, matches.length - shown.length))} more
            </button>
          )}
        </>
      )}
    </div>
  );
}
