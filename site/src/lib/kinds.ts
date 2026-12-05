import type { Access } from './registry';

/**
 * What kind of thing a listing is, worked out from how you get it. Nothing in a
 * manifest declares a kind, so it can't drift from the access entries. A listing
 * can be several kinds (an app that is also self-hostable).
 */
export const KINDS = [
  { id: 'online', label: 'Use online', tag: 'Online', path: 'online', blurb: 'Open it in your browser or connect to a hosted instance. Nothing to install.' },
  { id: 'mcp', label: 'MCP servers', tag: 'MCP', path: 'mcp', blurb: 'Tools for AI agents: MCP servers, and apps with an MCP endpoint.' },
  { id: 'app', label: 'Apps', tag: 'App', path: 'apps', blurb: 'Desktop and mobile apps you download and install.' },
  { id: 'cli', label: 'CLIs', tag: 'CLI', path: 'cli', blurb: 'Command-line tools you run with npx, uvx, Cargo or Homebrew.' },
  { id: 'skill', label: 'Skills', tag: 'Skill', path: 'skills', blurb: 'Skills for Claude Code and other coding agents.' },
  { id: 'self-host', label: 'Self-host', tag: 'Self-host', path: 'self-host', blurb: 'Run it on your own server with Docker Compose.' },
] as const;

export type Kind = (typeof KINDS)[number]['id'];

const APP_TYPES = new Set(['flatpak', 'fdroid', 'winget', 'apt']);
const CLI_TYPES = new Set(['npx', 'uvx', 'cargo']);
/** Installer formats mean an app; archives and bare binaries are how CLIs ship. */
const INSTALLER = /\.(dmg|pkg|msi|exe|appimage|deb|rpm|apk|flatpakref)$|\.pkg\.tar\.zst$/i;
const isInstaller = (a: Access) => (a.assets ?? []).some((x) => INSTALLER.test(new URL(x.url).pathname));

export function kindsOf(access: Access[], categories: string[]): Kind[] {
  const has = (test: (a: Access) => boolean) => access.some(test);
  const out: Kind[] = [];
  if (has((a) => a.type === 'web' || (a.type === 'mcp' && !!a.url))) out.push('online');
  if (has((a) => a.type === 'mcp') || categories.includes('mcp')) out.push('mcp');
  if (has((a) => APP_TYPES.has(a.type) || (a.type === 'brew' && !!a.cask) || (a.type === 'download' && isInstaller(a)))) out.push('app');
  if (has((a) => CLI_TYPES.has(a.type) || (a.type === 'brew' && !a.cask) || (a.type === 'download' && !isInstaller(a)))) out.push('cli');
  if (has((a) => a.type === 'skill')) out.push('skill');
  if (has((a) => a.type === 'compose')) out.push('self-host');
  return out;
}

export const TAG: Record<Kind, string> = Object.fromEntries(KINDS.map((k) => [k.id, k.tag])) as Record<Kind, string>;
