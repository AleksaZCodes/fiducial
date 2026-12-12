// Scales down the photos a save carries: the ones dropped into an entry's text,
// which Keystatic's rich text editor would otherwise write to the repository as
// they came off the camera.
//
// A photo keeps its name and format, because the text already points at it. So
// a PNG stays a PNG, and anything that is not a still photo is left alone.
import { extname } from "node:path";

export type Media = { dir: string; width: number };

const FORMATS: Record<string, "jpeg" | "png" | "webp"> = {
  ".jpg": "jpeg",
  ".jpeg": "jpeg",
  ".png": "png",
  ".webp": "webp",
};
const OPTIONS = { jpeg: { quality: 80 }, png: { compressionLevel: 9 }, webp: { quality: 80 } };

async function shrink(bytes: Buffer, format: "jpeg" | "png" | "webp", width: number) {
  const { default: sharp } = await import("sharp");
  const meta = await sharp(bytes).metadata();
  if ((meta.pages ?? 1) > 1) return bytes;
  const out = await sharp(bytes)
    .rotate()
    .resize({ width, withoutEnlargement: true })
    .toFormat(format, OPTIONS[format])
    .toBuffer();
  // EXIF orientations 5 to 8 turn the picture a quarter, so its width is its height.
  const shown = (meta.orientation ?? 1) >= 5 ? meta.height : meta.width;
  // A photo already small enough is left as it is: re-encoding it on every save
  // would cost quality for nothing.
  return (shown ?? 0) > width || out.length < bytes.length * 0.9 ? out : bytes;
}

/** The same save request, with its photos scaled down. */
export async function shrinkSave(request: Request, media: Media): Promise<Request> {
  const text = await request.text();
  const headers = new Headers(request.headers);
  headers.delete("content-length");
  const again = (body: string) =>
    new Request(request.url, { method: request.method, headers, body });

  let save: { additions?: { path: string; contents: string }[] };
  try {
    save = JSON.parse(text);
  } catch {
    return again(text); // Keystatic refuses it with its own message.
  }
  for (const addition of save.additions ?? []) {
    const format = FORMATS[extname(addition.path).toLowerCase()];
    if (!format || !addition.path.startsWith(`${media.dir}/`)) continue;
    try {
      const bytes = Buffer.from(addition.contents, "base64url");
      addition.contents = (await shrink(bytes, format, media.width)).toString("base64url");
    } catch (error) {
      // A file that cannot be read as a picture is saved as it is.
      console.warn(`Could not scale ${addition.path}: ${error}`);
    }
  }
  return again(JSON.stringify(save));
}
