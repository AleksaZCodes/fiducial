"use client";

import { type CSSProperties, type MouseEvent, useEffect, useState } from "react";

export interface PictureOptions {
  label: string;
  description?: string;
  /** What precedes the file's path in a stored value, e.g. `/images`. Empty for bare keys. */
  publicBase: string;
  /** The folder, under the media directory, that an upload from this field lands in. */
  folder: string;
  /** The frame the site shows the picture in, e.g. `16:9`. Preview only: nothing is cropped. */
  aspect?: string;
  /** Uploads wider than this are scaled down. */
  maxWidth?: number;
}

const isVideo = (path: string) => /\.(mp4|webm)$/i.test(path);

// A stored value is a path or key, with an optional focus point in its query.
function parseValue(value: string) {
  const [src = "", query = ""] = value.split("?");
  const match = /(?:^|&)focus=(\d{1,3}),(\d{1,3})/.exec(query);
  return { src, x: match ? Number(match[1]) : 50, y: match ? Number(match[2]) : 50 };
}
const packValue = (src: string, x: number, y: number) =>
  !src || (x === 50 && y === 50) ? src : `${src}?focus=${x},${y}`;

const fileOf = (src: string, publicBase: string) =>
  publicBase && src.startsWith(`${publicBase}/`) ? src.slice(publicBase.length + 1) : src;
const urlOf = (src: string, publicBase: string) =>
  /^https?:\/\//.test(src) ? src : `/api/media?file=${encodeURIComponent(fileOf(src, publicBase))}`;

const muted: CSSProperties = { fontSize: 12, opacity: 0.7 };
const button: CSSProperties = {
  font: "inherit",
  fontSize: 13,
  color: "inherit",
  background: "transparent",
  border: "1px solid rgba(128,128,128,0.5)",
  borderRadius: 4,
  padding: "5px 12px",
  cursor: "pointer",
};
const grid: CSSProperties = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fill, minmax(120px, 1fr))",
  gap: 8,
  maxHeight: 320,
  overflow: "auto",
  marginTop: 10,
};
const thumb: CSSProperties = {
  display: "block",
  width: "100%",
  height: 80,
  objectFit: "cover",
  borderRadius: 4,
};

export function PictureInput({
  value,
  onChange,
  label,
  description,
  publicBase,
  folder,
  aspect = "16:9",
  maxWidth,
}: PictureOptions & { value: string; onChange(value: string): void }) {
  const [files, setFiles] = useState<string[] | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const { src, x, y } = parseValue(value);
  const still = src !== "" && !isVideo(src);

  useEffect(() => {
    if (!open) return;
    fetch("/api/media")
      .then((response) => (response.ok ? response.json() : Promise.reject(response.statusText)))
      .then((list: string[]) => setFiles(list))
      .catch(() => setError("Could not list the pictures."));
  }, [open]);

  async function upload(file: File | undefined) {
    if (!file) return;
    setBusy(true);
    setError("");
    const query = new URLSearchParams({ name: file.name, folder });
    if (maxWidth) query.set("width", String(maxWidth));
    try {
      const response = await fetch(`/api/media?${query}`, {
        method: "POST",
        headers: { "x-fid-media": "1" },
        body: file,
      });
      if (!response.ok) throw new Error(await response.text());
      const { file: saved } = (await response.json()) as { file: string };
      onChange(publicBase ? `${publicBase}/${saved}` : saved);
      setOpen(false);
      setFiles(null);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  }

  function focus(event: MouseEvent<HTMLElement>) {
    if (event.type === "mousemove" && event.buttons !== 1) return;
    const box = event.currentTarget.getBoundingClientRect();
    const percent = (n: number) => Math.max(0, Math.min(100, Math.round(n * 100)));
    onChange(
      packValue(
        src,
        percent((event.clientX - box.left) / box.width),
        percent((event.clientY - box.top) / box.height),
      ),
    );
  }

  const [w, h] = aspect.split(":").map(Number);

  return (
    <fieldset
      style={{ border: "none", margin: 0, padding: 0, minWidth: 0, fontFamily: "system-ui, sans-serif" }}
      onDragOver={(event) => event.preventDefault()}
      onDrop={(event) => {
        event.preventDefault();
        upload(event.dataTransfer.files[0]);
      }}
    >
      <legend style={{ fontSize: 14, fontWeight: 500, padding: 0, marginBottom: 6 }}>{label}</legend>
      {description ? <div style={{ ...muted, marginBottom: 6 }}>{description}</div> : null}

      {still ? (
        <div style={{ display: "flex", gap: 14, flexWrap: "wrap", alignItems: "flex-start" }}>
          <div>
            <button
              type="button"
              aria-label="Set the focus point"
              title="Click or drag to set the focus point"
              onMouseDown={focus}
              onMouseMove={focus}
              style={{
                position: "relative",
                display: "block",
                padding: 0,
                border: "none",
                background: "none",
                cursor: "crosshair",
                lineHeight: 0,
              }}
            >
              <img
                src={urlOf(src, publicBase)}
                alt=""
                draggable={false}
                style={{ display: "block", maxWidth: 260, maxHeight: 200, borderRadius: 6 }}
              />
              <span
                style={{
                  position: "absolute",
                  left: `${x}%`,
                  top: `${y}%`,
                  width: 18,
                  height: 18,
                  margin: "-9px 0 0 -9px",
                  borderRadius: "50%",
                  border: "2px solid #fff",
                  boxShadow: "0 0 0 1px #000, 0 1px 6px rgba(0,0,0,0.5)",
                  pointerEvents: "none",
                }}
              />
            </button>
            <div style={{ ...muted, marginTop: 4 }}>Click or drag to set the focus</div>
          </div>
          <div>
            <img
              src={urlOf(src, publicBase)}
              alt=""
              style={{
                display: "block",
                width: 200,
                aspectRatio: w && h ? `${w} / ${h}` : "16 / 9",
                objectFit: "cover",
                objectPosition: `${x}% ${y}%`,
                borderRadius: 6,
              }}
            />
            <div style={{ ...muted, marginTop: 4 }}>How the site frames it ({aspect})</div>
          </div>
        </div>
      ) : null}

      <div style={{ ...muted, marginTop: 6, wordBreak: "break-all" }}>{value || "No picture"}</div>

      <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 8 }}>
        <label style={button}>
          {busy ? "Processing…" : "Upload"}
          <input
            type="file"
            accept="image/*,video/mp4,video/webm"
            disabled={busy}
            style={{ display: "none" }}
            onChange={(event) => {
              upload(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
        </label>
        <button type="button" style={button} onClick={() => setOpen(!open)}>
          {open ? "Close" : "Choose existing"}
        </button>
        {still && (x !== 50 || y !== 50) ? (
          <button type="button" style={button} onClick={() => onChange(src)}>
            Reset focus
          </button>
        ) : null}
        {value ? (
          <button type="button" style={button} onClick={() => onChange("")}>
            Remove
          </button>
        ) : null}
      </div>
      {error ? <p style={{ color: "#d4351c", fontSize: 13 }}>{error}</p> : null}

      {open && files ? (
        files.length === 0 ? (
          <p style={muted}>No pictures yet.</p>
        ) : (
          <div style={grid}>
            {files.map((file) => (
              <button
                key={file}
                type="button"
                title={file}
                style={{ ...button, padding: 4, textAlign: "left", overflow: "hidden" }}
                onClick={() => {
                  onChange(publicBase ? `${publicBase}/${file}` : file);
                  setOpen(false);
                }}
              >
                {isVideo(file) ? (
                  <span style={thumb}>video</span>
                ) : (
                  <img src={urlOf(file, "")} alt="" loading="lazy" style={thumb} />
                )}
                <span style={{ ...muted, display: "block", whiteSpace: "nowrap" }}>{file}</span>
              </button>
            ))}
          </div>
        )
      ) : null}
    </fieldset>
  );
}
