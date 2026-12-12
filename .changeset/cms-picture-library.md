---
"@fiducial/cli": minor
---

cms: `[cms] media_field = "library"` gives Keystatic an upload, browse and focus-point field that keeps stored values as they are. A save no longer drops empty text, picture and relation fields, which failed the next derive. content: block scalars (`>-`, `|-`), which Keystatic writes for long values, are read as text instead of being published with the marker in them. content: a collection may set `body_required = false`.
