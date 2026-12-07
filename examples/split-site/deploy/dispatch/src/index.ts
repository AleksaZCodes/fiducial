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

const table: Table = {
  hosts: ["from.aleksa.works"],
  mounts: [
    { host: "from.aleksa.works", path: "/to", unit: "gift" },
    { host: "from.aleksa.works", path: "/to/*/card", unit: "card" },
    { host: "from.aleksa.works", path: "/to/that/those/*", unit: "thanks" },
  ],
  provisioned: null,
};

const bindings: Record<string, string> = {
  "card": "SVC_CARD",
  "gift": "SVC_GIFT",
  "thanks": "SVC_THANKS",
};

const suffix = "";

type Service = { fetch(request: Request): Promise<Response> };

export default {
  async fetch(request: Request, env: Record<string, Service>): Promise<Response> {
    const url = new URL(request.url);
    let host = url.hostname;
    if (suffix !== "" && host.endsWith(suffix)) host = host.slice(0, host.length - suffix.length);
    const unit = resolve(table, host, url.pathname);
    if (unit === null) return new Response("Not Found", { status: 404 });
    return env[bindings[unit]].fetch(request);
  },
};
