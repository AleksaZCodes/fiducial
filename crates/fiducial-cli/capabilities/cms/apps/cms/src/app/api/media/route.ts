// Lists, serves and takes in the pictures of `[cms] media_field = "library"`.
//
// The editor has no login, so this writes to the checkout for whoever can reach
// it. Three things keep that to the person at the keyboard: it exists only in
// `next dev`, it answers only to a loopback host name (a page elsewhere cannot
// rebind its own name onto it), and an upload needs a header that a cross-origin
// page cannot send without a preflight this route never approves.
import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { basename, extname, join, resolve, sep } from "node:path";
import { media } from "../../../../keystatic.config";

const TYPES: Record<string, string> = {
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".png": "image/png",
  ".gif": "image/gif",
  ".svg": "image/svg+xml",
  ".webp": "image/webp",
  ".avif": "image/avif",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
};
// Stored as they arrive: re-encoding would flatten an animation or a drawing.
const AS_IS = new Set([".mp4", ".webm", ".svg", ".gif"]);
const PHOTO = new Set([".jpg", ".jpeg", ".png", ".webp", ".avif", ".heic", ".heif", ".tif", ".tiff"]);
const MAX_BYTES = 25 * 1024 * 1024;

// The editor runs from the repository root (`dev.mjs root`).
const root = () => resolve(process.cwd(), media.dir);

/** A path inside the media directory, or nothing. */
function inside(path: string): string | null {
  const abs = resolve(root(), path);
  return abs.startsWith(root() + sep) ? abs : null;
}

function refused(request: Request): Response | null {
  const host = (request.headers.get("host") ?? "").replace(/:\d+$/, "");
  const local = ["localhost", "127.0.0.1", "[::1]"].includes(host);
  if (process.env.NODE_ENV !== "development" || !local) {
    return new Response("Not found", { status: 404 });
  }
  return null;
}

export async function GET(request: Request): Promise<Response> {
  const no = refused(request);
  if (no) return no;
  const file = new URL(request.url).searchParams.get("file");
  if (file === null) {
    const names = await readdir(root(), { recursive: true }).catch(() => [] as string[]);
    const list = names
      .map((n) => n.split(sep).join("/"))
      .filter((n) => TYPES[extname(n).toLowerCase()] && !basename(n).startsWith("."))
      .sort();
    return Response.json(list);
  }
  const abs = inside(file);
  const type = TYPES[extname(file).toLowerCase()];
  const body = abs && type ? await readFile(abs).catch(() => null) : null;
  if (!body || !type) return new Response("Not found", { status: 404 });
  return new Response(new Uint8Array(body), {
    headers: {
      "content-type": type,
      // An SVG opened on its own could otherwise run script in the editor's origin.
      "content-security-policy": "sandbox",
      "x-content-type-options": "nosniff",
      "cache-control": "no-store",
    },
  });
}

export async function POST(request: Request): Promise<Response> {
  const no = refused(request);
  if (no) return no;
  if (request.headers.get("x-fid-media") !== "1") {
    return new Response("Missing header", { status: 403 });
  }
  const query = new URL(request.url).searchParams;
  const name = basename(query.get("name") ?? "upload");
  const extension = extname(name).toLowerCase();
  const asIs = AS_IS.has(extension);
  if (!asIs && !PHOTO.has(extension)) {
    return new Response("Only images and mp4 or webm video can be uploaded.", { status: 400 });
  }
  const folder = inside(query.get("folder") || "uploads");
  if (!folder) return new Response("That folder is outside the media directory.", { status: 400 });

  const tooLarge = () => new Response("The file is empty or larger than 25 MB.", { status: 413 });
  if (Number(request.headers.get("content-length")) > MAX_BYTES) return tooLarge();
  let bytes: Uint8Array = new Uint8Array(await request.arrayBuffer());
  if (bytes.length === 0 || bytes.length > MAX_BYTES) return tooLarge();

  if (!asIs) {
    const width = Number(query.get("width")) || 2400;
    try {
      const { default: sharp } = await import("sharp");
      // Upright, no wider than the cap, WebP. The shape is never cropped: the
      // focus point says what stays in view.
      bytes = await sharp(bytes)
        .rotate()
        .resize({ width, withoutEnlargement: true })
        .webp({ quality: 80 })
        .toBuffer();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      return new Response(`Could not process the image: ${message}`, { status: 400 });
    }
  }

  const stem =
    name
      .slice(0, name.length - extension.length)
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "") || "upload";
  const ending = asIs ? extension : ".webp";
  await mkdir(folder, { recursive: true });
  for (let n = 1; ; n++) {
    const target = join(folder, `${stem}${n === 1 ? "" : `-${n}`}${ending}`);
    try {
      // `wx` fails on an existing file, so an upload never overwrites one.
      await writeFile(target, bytes, { flag: "wx" });
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "EEXIST") continue;
      throw error;
    }
    return Response.json({ file: target.slice(root().length + 1).split(sep).join("/") });
  }
}
