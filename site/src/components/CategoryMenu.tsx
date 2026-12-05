import { useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command';

const num = new Intl.NumberFormat('en');

/** The searchable "More" list of categories. Its own chunk, loaded only when there are more categories than buttons. */
export default function CategoryMenu({ rest, chip, onChoose }: { rest: [string, number][]; chip: string; onChoose: (c: string) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" className={chip}>More ({num.format(rest.length)})</button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-72 rounded-none border border-foreground p-0">
        <Command>
          <CommandInput placeholder="Find a category" />
          <CommandList>
            <CommandEmpty>No category found.</CommandEmpty>
            {rest.map(([c, n]) => (
              <CommandItem key={c} value={c} onSelect={() => { setOpen(false); onChoose(c); }} className="rounded-none font-mono text-[11px] uppercase">
                <span className="min-w-0 flex-1 truncate">{c}</span>
                <span className="text-muted-foreground">{num.format(n)}</span>
              </CommandItem>
            ))}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
