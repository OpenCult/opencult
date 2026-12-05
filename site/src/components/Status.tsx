import type { DataPosture } from '@/lib/registry';
import { POSTURE } from '@/lib/registry';

/** A status square plus its label. Shape, not colour, carries the meaning. */
export function Status({ data, className = '' }: { data: DataPosture; className?: string }) {
  const p = POSTURE[data];
  return (
    <span className={`inline-flex items-center gap-2 font-mono text-[11px] uppercase tracking-wide ${className}`}>
      <span className={`sq sq-${p.square}`} aria-hidden="true" />
      {p.label}
    </span>
  );
}
