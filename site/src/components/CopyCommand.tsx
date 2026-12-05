import { useState } from 'react';
import { Button } from '@/components/ui/button';

/** A shell command with a copy button. The label repeats the action once it's done. */
export function CopyCommand({ command, label = 'Copy' }: { command: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Clipboard can be blocked (http, iframes); the text stays selectable.
    }
  }
  return (
    <div className="flex items-stretch border border-foreground">
      <pre className="min-w-0 flex-1 overflow-x-auto px-4 py-3 font-mono text-[11px] leading-[22px] sm:text-[11px]">
        {command.split('\n').map((line, i) => (
          <div key={i}>
            <span className="select-none text-muted-foreground">$ </span>
            {line}
          </div>
        ))}
      </pre>
      <Button
        type="button"
        onClick={copy}
        className="h-auto shrink-0 self-stretch border-l border-foreground px-4 font-mono text-[11px] uppercase"
        aria-live="polite"
      >
        {copied ? 'Copied' : label}
      </Button>
    </div>
  );
}
