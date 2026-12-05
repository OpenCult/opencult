import { useEffect, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { CopyCommand } from '@/components/CopyCommand';

/** What opencult-wasm's step() returns. See crates/opencult-wasm/src/lib.rs. */
interface Question {
  id: string;
  type: 'text' | 'secret' | 'toggle' | 'select' | 'number' | 'domain' | 'url' | 'email';
  prompt: string;
  help?: string | null;
  options?: string[];
  min?: number | null;
  max?: number | null;
}
interface Ask {
  question: Question;
  suggestion: { kind: 'none' | 'generated' | 'value'; shown?: string };
  error: string | null;
}
interface Plan {
  listing: string;
  env: Record<string, { value: string; secret?: boolean }>;
  dependencies: { name: string; engine: string; mode: string }[];
  domains: { service: string; port: number; host: string }[];
}
interface Done {
  plan: Plan;
  show_once: { question: string; prompt: string; value: string }[];
}
type Step = { ask: Ask } | { done: Done } | { errors: string[] };
interface Wasm { step(manifest: string, inputs: string): string }

interface Props {
  id: string;
  name: string;
  manifestUrl: string;
  wasmUrl: string;
  providers: { name: string; url: string }[];
}

const field =
  'h-11 w-full border border-foreground bg-background px-3 font-mono text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-foreground';
const quote = (v: string) => (/^[\w@%+=:,./-]+$/.test(v) ? v : "'" + v.replace(/'/g, "'\\''") + "'");
const ENGINES: Record<string, string> = { postgres: 'PostgreSQL', mysql: 'MySQL', mariadb: 'MariaDB', mongodb: 'MongoDB', redis: 'Redis', sqlite: 'SQLite' };
const envLine = (k: string, v: string) => k + '=' + (/^[\w@%+=:,./-]*$/.test(v) ? v : JSON.stringify(v));

export function DeployWizard({ id, name, manifestUrl, wasmUrl, providers }: Props) {
  const [manifest, setManifest] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [answers, setAnswers] = useState<Record<string, string>>({});
  const [useDefault, setUseDefault] = useState<string[]>([]);
  const [history, setHistory] = useState<string[]>([]);
  // Ids of secret questions: their answers never go into the copied command.
  const [secrets, setSecrets] = useState<string[]>([]);
  const [step, setStep] = useState<Step | null>(null);
  const [value, setValue] = useState('');
  const wasm = useRef<Wasm | null>(null);
  const input = useRef<HTMLInputElement | HTMLSelectElement | null>(null);

  useEffect(() => {
    (async () => {
      try {
        const [text, mod] = await Promise.all([
          fetch(manifestUrl).then((r) => (r.ok ? r.text() : Promise.reject(new Error(r.status + ' from ' + manifestUrl)))),
          import(/* @vite-ignore */ wasmUrl + 'opencult_wasm.js'),
        ]);
        await mod.default({ module_or_path: wasmUrl + 'opencult_wasm_bg.wasm' });
        wasm.current = mod;
        setManifest(text);
      } catch (e) {
        setFailed(String(e));
      }
    })();
  }, [manifestUrl, wasmUrl]);

  useEffect(() => {
    if (!manifest || !wasm.current) return;
    const out = JSON.parse(wasm.current.step(manifest, JSON.stringify({ answers, use_default: useDefault }))) as Step;
    setStep(out);
    setValue('');
  }, [manifest, answers, useDefault]);

  useEffect(() => input.current?.focus(), [step]);

  if (failed) return <p className="text-[15px]">Couldn't load the wizard: {failed}</p>;
  if (!step) return <p className="text-[15px] text-muted-foreground">Loading {name}'s questions…</p>;
  if ('errors' in step) {
    return (
      <div className="text-[15px]">
        <p>This listing can't be resolved:</p>
        <ul className="mt-2 list-disc pl-5 font-mono text-[13px]">{step.errors.map((e) => <li key={e}>{e}</li>)}</ul>
      </div>
    );
  }

  const back = () => {
    const last = history[history.length - 1];
    if (!last) return;
    setHistory(history.slice(0, -1));
    const { [last]: _, ...rest } = answers;
    setAnswers(rest);
    setUseDefault(useDefault.filter((x) => x !== last));
  };

  if ('ask' in step) {
    const { question: q, suggestion: s, error } = step.ask;
    const hint = s.kind === 'generated' ? 'Leave blank to generate one.' : s.kind === 'value' ? 'Leave blank for: ' + s.shown : null;
    const submit = (e: React.FormEvent) => {
      e.preventDefault();
      if (history[history.length - 1] !== q.id) setHistory([...history, q.id]);
      if (q.type === 'secret' && !secrets.includes(q.id)) setSecrets([...secrets, q.id]);
      if (value === '' && s.kind !== 'none') setUseDefault([...useDefault, q.id]);
      else setAnswers({ ...answers, [q.id]: value });
    };
    return (
      <form onSubmit={submit} className="max-w-xl">
        <p className="font-mono text-[11px] uppercase text-muted-foreground">Question {history.length + 1}</p>
        <label htmlFor="wizard-answer" className="mt-2 block text-[20px] leading-snug">{q.prompt}</label>
        {q.help && <p className="mt-2 text-[15px] text-muted-foreground">{q.help}</p>}
        <div className="mt-4">
          {q.type === 'select' ? (
            <select id="wizard-answer" ref={(el) => { input.current = el; }} className={field} value={value} onChange={(e) => setValue(e.target.value)}>
              <option value="">{s.kind === 'value' ? 'Default (' + s.shown + ')' : 'Choose…'}</option>
              {(q.options ?? []).map((o) => <option key={o} value={o}>{o}</option>)}
            </select>
          ) : q.type === 'toggle' ? (
            <select id="wizard-answer" ref={(el) => { input.current = el; }} className={field} value={value} onChange={(e) => setValue(e.target.value)}>
              <option value="">{s.kind === 'value' ? 'Default (' + s.shown + ')' : 'Choose…'}</option>
              <option value="yes">Yes</option>
              <option value="no">No</option>
            </select>
          ) : (
            <input
              id="wizard-answer"
              ref={(el) => { input.current = el; }}
              className={field}
              type={q.type === 'secret' ? 'password' : q.type === 'number' ? 'number' : q.type === 'email' ? 'email' : 'text'}
              inputMode={q.type === 'url' || q.type === 'domain' ? 'url' : undefined}
              autoComplete="off"
              spellCheck={false}
              min={q.min ?? undefined}
              max={q.max ?? undefined}
              placeholder={q.type === 'domain' ? 'app.example.com' : undefined}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              aria-invalid={error ? true : undefined}
              aria-describedby={error ? 'wizard-error' : undefined}
            />
          )}
        </div>
        {hint && <p className="mt-2 text-[13px] text-muted-foreground">{hint}</p>}
        {error && <p id="wizard-error" className="mt-2 text-[13px]" role="alert">✗ {error}</p>}
        <div className="mt-6 flex gap-3">
          <Button type="submit" className="h-11 px-5 font-mono text-[11px] uppercase">Next</Button>
          {history.length > 0 && (
            <Button type="button" variant="outline" onClick={back} className="h-11 border-foreground px-5 font-mono text-[11px] uppercase">Back</Button>
          )}
        </div>
      </form>
    );
  }

  return <Result id={id} name={name} done={step.done} answers={answers} secrets={secrets} providers={providers} restart={() => { setAnswers({}); setUseDefault([]); setHistory([]); setSecrets([]); }} />;
}

function Result({ id, name, done, answers, secrets, providers, restart }: {
  id: string; name: string; done: Done; answers: Record<string, string>; secrets: string[];
  providers: Props['providers']; restart: () => void;
}) {
  const { plan, show_once } = done;
  // Secret answers stay out of the command; the CLI asks for them (or generates them) itself.
  const command = 'npx opencult deploy ' + id + Object.entries(answers)
    .filter(([k]) => !secrets.includes(k))
    .map(([k, v]) => ' --set ' + quote(k + '=' + v))
    .join('');
  const [download, planUrl] = useMemo(() => {
    const dotenv = '# ' + name + ', planned on opencult.org. Contains secrets.\n' + Object.entries(plan.env).map(([k, v]) => envLine(k, v.value)).join('\n') + '\n';
    return [
      URL.createObjectURL(new Blob([dotenv], { type: 'text/plain' })),
      URL.createObjectURL(new Blob([JSON.stringify(plan, null, 2)], { type: 'application/json' })),
    ];
  }, [name, plan]);
  useEffect(() => () => { URL.revokeObjectURL(download); URL.revokeObjectURL(planUrl); }, [download, planUrl]);

  return (
    <div className="max-w-2xl">
      <p className="text-[20px]">That's everything {name} needs.</p>
      <p className="mt-2 text-[15px] text-muted-foreground">Your answers stayed in this page. Nothing was sent anywhere.</p>

      <h3 className="mt-8 font-mono text-[15px]">Run it on your machine or server</h3>
      <p className="mt-2 text-[15px]">Needs Docker. The CLI asks for anything secret itself.</p>
      <div className="mt-3"><CopyCommand command={command} /></div>

      {providers.length > 0 && (
        <>
          <h3 className="mt-8 font-mono text-[15px]">Or deploy on a provider</h3>
          <ul className="mt-2 text-[15px]">
            {providers.map((p) => (
              <li key={p.name}><a className="inline-flex min-h-11 items-center underline underline-offset-4" href={p.url} target="_blank" rel="noopener noreferrer">Deploy on {p.name}</a></li>
            ))}
          </ul>
        </>
      )}

      <h3 className="mt-8 font-mono text-[15px]">Or take the plan</h3>
      <ul className="mt-2 text-[15px]">
        <li><a className="inline-flex min-h-11 items-center underline underline-offset-4" href={download} download={id + '.env'}>{id}.env</a> <span className="text-muted-foreground">the environment, with generated secrets</span></li>
        <li><a className="inline-flex min-h-11 items-center underline underline-offset-4" href={planUrl} download={id + '.plan.json'}>{id}.plan.json</a> <span className="text-muted-foreground">the full deploy plan: services, domains, dependencies</span></li>
      </ul>
      {plan.dependencies.some((d) => d.mode === 'provision') && (
        <p className="mt-2 text-[13px] text-muted-foreground">
          It also needs {plan.dependencies.filter((d) => d.mode === 'provision').map((d) => ENGINES[d.engine] ?? d.engine).join(' and ')}, which the CLI adds for you.
        </p>
      )}

      {show_once.length > 0 && (
        <>
          <h3 className="mt-8 font-mono text-[15px]">Generated for you</h3>
          <p className="mt-2 text-[13px] text-muted-foreground">Shown once. Copy them now if you use the files above.</p>
          <dl className="mt-2 divide-y divide-foreground border-y border-foreground text-[15px]">
            {show_once.map((s) => (
              <div key={s.question} className="grid gap-1 py-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] sm:gap-3">
                <dt>{s.prompt}</dt>
                <dd className="font-mono text-[13px] [overflow-wrap:anywhere]">{s.value}</dd>
              </div>
            ))}
          </dl>
        </>
      )}

      <Button type="button" variant="outline" onClick={restart} className="mt-8 h-11 border-foreground px-5 font-mono text-[11px] uppercase">Start over</Button>
    </div>
  );
}
