// Derived by fid-address from [hosts], [[mounts]] and [apps] in fiducial.toml — do not edit.

export type Mount = { readonly host: string; readonly path: string; readonly unit: string };

export type Table = {
  readonly hosts: readonly string[];
  readonly mounts: readonly Mount[];
  readonly provisioned?: string | null;
};

function decodePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/%([0-9a-f]{2})/gi, (m, h) => {
    const c = String.fromCharCode(parseInt(h, 16));
    if (c === "/" || c === "\\") return "/";
    return /[A-Za-z0-9._~-]/.test(c) ? c : m;
  });
}

export function normalizePath(path: string): string[] {
  const out: string[] = [];
  for (const seg of decodePath(path.split(/[?#]/)[0]).split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") out.pop();
    else out.push(seg);
  }
  return out;
}

function hostMatches(pattern: string, host: string): boolean {
  if (!pattern.startsWith("*.")) return pattern === host;
  const base = pattern.slice(2);
  if (!host.endsWith("." + base)) return false;
  const label = host.slice(0, host.length - base.length - 1);
  return label.length > 0 && !label.includes(".");
}

export function hostOf(hosts: readonly string[], host: string): string | null {
  const h = host.toLowerCase().split(":")[0].replace(/\.$/, "");
  return (
    hosts.find((x) => !x.startsWith("*.") && x === h) ??
    hosts.find((x) => x.startsWith("*.") && hostMatches(x, h)) ??
    null
  );
}

function covers(pattern: readonly string[], path: readonly string[]): boolean {
  return path.length >= pattern.length && pattern.every((p, i) => p === "*" || p === path[i]);
}

function compare(a: readonly string[], b: readonly string[]): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] === b[i]) continue;
    if (a[i] === "*") return -1;
    if (b[i] === "*") return 1;
    return a[i] < b[i] ? -1 : 1;
  }
  return a.length - b.length;
}

export function resolve(table: Table, host: string, path: string): string | null {
  const known = hostOf(table.hosts, host);
  if (known === null) {
    const h = host.toLowerCase().split(":")[0].replace(/\.$/, "");
    const inside = table.hosts.some((x) => {
      const base = x.startsWith("*.") ? x.slice(2) : x;
      return h === base || h.endsWith("." + base);
    });
    return inside ? null : table.provisioned ?? null;
  }
  const segs = normalizePath(path);
  let best: { pattern: string[]; unit: string } | null = null;
  for (const m of table.mounts) {
    if (m.host !== known) continue;
    const pattern = normalizePath(m.path);
    if (!covers(pattern, segs)) continue;
    if (best === null || compare(pattern, best.pattern) > 0) best = { pattern, unit: m.unit };
  }
  return best === null ? null : best.unit;
}

export const unit = "spaces";

export const hosts: readonly string[] = ["*.aleksa.works", "aleksa.works", "from.aleksa.works"];

export const mounts: readonly Mount[] = [
  { host: "*.aleksa.works", path: "/", unit: "spaces" },
];

export const reserved: readonly Mount[] = [
  { host: "aleksa.works", path: "/", unit: "web" },
  { host: "from.aleksa.works", path: "/to", unit: "gift" },
  { host: "from.aleksa.works", path: "/to/*/card", unit: "card" },
  { host: "from.aleksa.works", path: "/to/that/those/*", unit: "thanks" },
];

export const provisionsHosts = true;

const table: Table = { hosts, mounts: [...mounts, ...reserved], provisioned: provisionsHosts ? unit : null };

export function ownerOf(host: string, path: string): string | null {
  return resolve(table, host, path);
}

export function isReserved(host: string, path: string): boolean {
  const owner = ownerOf(host, path);
  return owner !== null && owner !== unit;
}

export const policy = {
  trust: "isolated" as "shared" | "isolated",
  sessionCookie: false,
  cookieDomain: null as string | null,
  connectSrc: [] as readonly string[],
  frameAncestors: [] as readonly string[],
  cors: { credentialed: [] as readonly string[], plain: [] as readonly string[] },
};

function originMatches(pattern: string, origin: string): boolean {
  const wildcard = pattern.indexOf("://*.");
  if (wildcard < 0) return pattern === origin;
  const scheme = pattern.slice(0, wildcard + 3);
  if (!origin.startsWith(scheme)) return false;
  return hostOf([pattern.slice(wildcard + 3)], origin.slice(scheme.length)) !== null;
}

export function originAllowed(origin: string, credentialed: boolean): boolean {
  const list = credentialed ? policy.cors.credentialed : [...policy.cors.credentialed, ...policy.cors.plain];
  return list.some((p) => originMatches(p, origin));
}

const declaredDomains: readonly string[] = ["aleksa.works", "from.aleksa.works"];

export function provisionable(hostname: string): boolean {
  const h = hostname.trim().toLowerCase();
  if (h.length === 0 || h.length > 253) return false;
  const labels = h.split(".");
  if (labels.length < 2) return false;
  if (!labels.every((l) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(l))) return false;
  if (/^[0-9]+$/.test(labels[labels.length - 1])) return false;
  return !declaredDomains.some((d) => h === d || h.endsWith("." + d) || d.endsWith("." + h));
}

export function runtimeOriginAllowed(origin: string, registered: (hostname: string) => boolean): boolean {
  let url: URL;
  try {
    url = new URL(origin);
  } catch {
    return false;
  }
  if (url.protocol !== "https:" || url.origin !== origin) return false;
  return provisionable(url.hostname) && registered(url.hostname);
}
