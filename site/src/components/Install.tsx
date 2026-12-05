import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { CopyCommand } from '@/components/CopyCommand';

const WAYS = [
  { id: 'npx', label: 'npx', command: 'npx opencult' },
  { id: 'brew', label: 'Homebrew', command: 'brew install opencult/tap/opencult' },
  { id: 'cargo', label: 'Cargo', command: 'cargo install opencult' },
];

export function Install() {
  return (
    <Tabs defaultValue="npx" className="w-full max-w-xl">
      <TabsList className="h-auto gap-0 bg-transparent p-0" aria-label="Ways to install the CLI">
        {WAYS.map((w) => (
          <TabsTrigger
            key={w.id}
            value={w.id}
            className="h-8 flex-none rounded-none border border-b-0 border-transparent px-3 font-mono text-[11px] uppercase text-muted-foreground after:hidden hover:text-foreground focus-visible:text-foreground data-active:border-foreground! data-active:bg-foreground! data-active:text-background!"
          >
            {w.label}
          </TabsTrigger>
        ))}
      </TabsList>
      {WAYS.map((w) => (
        <TabsContent key={w.id} value={w.id} className="mt-0">
          <CopyCommand command={w.command} />
        </TabsContent>
      ))}
    </Tabs>
  );
}
