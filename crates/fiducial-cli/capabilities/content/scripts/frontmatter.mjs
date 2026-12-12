// The frontmatter reader, shared by every deriver that reads an entry.
//
// It reads the subset of YAML a writer emits for frontmatter: scalars, quoted
// scalars, wrapped (folded) scalars, block scalars (`|`, `>`, which Keystatic
// writes for any long or multi-line value), block sequences, flow sequences,
// and block sequences of flat mappings (`- label: x` followed by `  value: y`).
// Not a YAML implementation: no anchors and no nested mappings below a list
// item, because nothing writes those here and a parser that pretended to handle
// them would be the more dangerous failure.
//
// Anything it cannot read, it reports. Silence made the first version look like
// it worked.

/** A single scalar: quoted string, number, boolean, or plain text. */
export function parseScalar(raw) {
  const v = raw.trim();
  if (v === "") return "";
  if (v.startsWith('"') && v.endsWith('"') && v.length > 1) {
    return v.slice(1, -1).replace(/\\"/g, '"');
  }
  // In single quotes the only escape is a doubled quote.
  if (v.startsWith("'") && v.endsWith("'") && v.length > 1) {
    return v.slice(1, -1).replace(/''/g, "'");
  }
  if (v.startsWith("[") && v.endsWith("]")) {
    const inner = v.slice(1, -1).trim();
    return inner ? inner.split(",").map((p) => parseScalar(p)) : [];
  }
  if (v === "true" || v === "false") return v === "true";
  if (/^-?\d+(\.\d+)?$/.test(v)) return Number(v);
  return v;
}

const KEY = /^([A-Za-z_][\w-]*):(?:\s+(.*)|\s*)$/;
const DASH_KEY = /^(\s*)-\s+([A-Za-z_][\w-]*):(?:\s+(.*)|\s*)$/;
const DASH = /^(\s*)-(?:\s+(.*)|\s*)$/;

// `key: >-`, `- |` and their kin: what introduces a block scalar.
const BLOCK = /^(\s*(?:-\s+)?)((?:[A-Za-z_][\w-]*:)|(?<=-\s+))(\s*)([|>])([1-9]?)([+-]?)([1-9]?)\s*$/;
const indentOf = (line) => line.length - line.trimStart().length;

/** The text of a block scalar, from its lines with their indentation intact. */
function blockText(lines, indent, style, chomp) {
  const rows = lines.map((l) => (l.trim() ? l.slice(indent) : ""));
  let end = rows.length;
  while (end > 0 && rows[end - 1] === "") end--;
  const kept = rows.slice(0, end);
  let text = "";
  for (let i = 0; i < kept.length; i++) {
    if (i === 0) {
      text = kept[0];
      continue;
    }
    if (style === "|") {
      text += `\n${kept[i]}`;
      continue;
    }
    // Folded: a line break is a space, a blank line is a line break, and lines
    // indented further keep their breaks.
    let blanks = 0;
    while (kept[i] === "") {
      blanks++;
      i++;
    }
    const literal = /^\s/.test(kept[i]) || /^\s/.test(kept[i - blanks - 1]);
    const joint = blanks ? "\n".repeat(blanks + (literal ? 1 : 0)) : literal ? "\n" : " ";
    text += `${joint}${kept[i]}`;
  }
  if (chomp === "-" || !text) return text;
  return chomp === "+" ? `${text}${"\n".repeat(rows.length - end + 1)}` : `${text}\n`;
}

/**
 * Replaces every block scalar with a placeholder, before the line handling below,
 * which drops blank and `#` lines and would read the block as YAML.
 */
function takeBlocks(source) {
  const raw = source.split("\n").map((l) => l.replace(/\r$/, ""));
  const lines = [];
  const blocks = [];
  for (let i = 0; i < raw.length; i++) {
    const m = BLOCK.exec(raw[i]);
    if (!m) {
      lines.push(raw[i]);
      continue;
    }
    const [, lead, key, , style, before, chomp, after] = m;
    // Content is indented further than the key it belongs to (or the dash).
    const parent = key ? lead.length : indentOf(raw[i]);
    const inside = [];
    while (i + 1 < raw.length && (!raw[i + 1].trim() || indentOf(raw[i + 1]) > parent)) {
      inside.push(raw[++i]);
    }
    const explicit = Number(before || after);
    const first = inside.find((l) => l.trim());
    const indent = explicit ? parent + explicit : first ? indentOf(first) : 0;
    lines.push(`${lead}${key}${key ? " " : ""}\u0000${blocks.length}`);
    blocks.push(blockText(inside, indent, style, chomp));
  }
  return { lines, blocks };
}

/**
 * `---` block → an object, plus the body after it.
 *
 * `onError` is called with a message rather than thrown, so each deriver can
 * fail in its own voice with its own file name attached.
 */
export function frontmatter(md, onError = () => {}) {
  const m = md.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
  if (!m) {
    onError("no frontmatter. An entry starts with a --- block.");
    return { meta: {}, body: md.trim() };
  }

  // A writer folds a long value onto indented lines, quoted or not. Unfold
  // first, so a value is read whole whichever kind of line it started on. A line
  // starts something new when it is a dash, a top-level key, or a key at the
  // indent of the mapping the last dash opened; anything else continues.
  const lines = [];
  let objectIndent = -1;
  const { lines: source, blocks } = takeBlocks(m[1]);
  const scalar = (v) => (v.startsWith("\u0000") ? blocks[Number(v.slice(1))] : parseScalar(v));
  for (const line of source) {
    const text = line.trim();
    if (!text || text.startsWith("#")) continue;
    const indent = line.length - line.trimStart().length;
    const dashKey = DASH_KEY.exec(line);
    if (dashKey) {
      objectIndent = indent + 2;
      lines.push(line);
    } else if (DASH.test(line)) {
      objectIndent = -1;
      lines.push(line);
    } else if (indent === 0 && KEY.test(line)) {
      objectIndent = -1;
      lines.push(line);
    } else if (objectIndent >= 0 && indent === objectIndent && KEY.test(text)) {
      lines.push(line);
    } else if (lines.length > 0) {
      lines[lines.length - 1] += ` ${text}`;
    } else {
      lines.push(line);
    }
  }

  const meta = {};
  let key = null;
  let current = null;

  for (const line of lines) {
    const dashKey = DASH_KEY.exec(line);
    if (dashKey && key) {
      if (!Array.isArray(meta[key])) meta[key] = meta[key] === "" ? [] : [meta[key]];
      current = { [dashKey[2]]: scalar(dashKey[3] ?? "") };
      meta[key].push(current);
      continue;
    }

    const dash = DASH.exec(line);
    if (dash && key) {
      current = null;
      if (!Array.isArray(meta[key])) meta[key] = meta[key] === "" ? [] : [meta[key]];
      meta[key].push(scalar(dash[2] ?? ""));
      continue;
    }

    const indented = /^\s+/.test(line);
    const kv = KEY.exec(line.trim());
    if (indented && kv && current) {
      current[kv[1]] = scalar(kv[2] ?? "");
      continue;
    }

    const top = KEY.exec(line);
    if (top) {
      key = top[1];
      current = null;
      const raw = (top[2] ?? "").trim();
      // `alt: The Acme icon: a white drop` is not YAML: a plain scalar may not
      // contain ": ". Quote the value.
      if (raw && !/^["'[|>]/.test(raw) && (raw.includes(": ") || raw.endsWith(":"))) {
        onError(
          `\`${key}\` contains a colon and is not quoted, which is not valid YAML.\n` +
            `  Write it as: ${key}: "${raw.replace(/"/g, '\\"')}"`,
        );
      }
      meta[key] = scalar(raw);
      continue;
    }

    onError(`cannot read frontmatter line: ${JSON.stringify(line)}`);
  }

  return { meta, body: m[2].trim() };
}
