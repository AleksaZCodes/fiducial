---
"@fiducial/cli": minor
---

cms: `[cms] media_field = "library"` gives Keystatic an upload, browse and focus-point field that keeps stored values as they are. A save no longer drops empty text, picture and relation fields, which failed the next derive. content: block scalars (`>-`, `|-`), which Keystatic writes for long values, are read as text instead of being published with the marker in them. content: a collection may set `body_required = false`. cms: a photo dropped into an entry's text is scaled down on save. cms: with more than one locale, an entry links to a side-by-side view of its other language. cms: `[cms] preview_url` and `[cms.previews]` give entries a preview of their page on the local site.
