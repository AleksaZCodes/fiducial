# fiducial:content — Content Skill

Everything a person reads is content, and content is one layer.

## What this replaces

Before this capability, a product derived user-visible material through four
unrelated mechanisms, each invented separately:

| What | Declared in | Shape |
|---|---|---|
| UI strings | `messages/<locale>.json` | flat key/value |
| Legal prose | `[legal]` + jurisdiction | generated from a fact |
| Brand facts | `[brand]` | flat settings |
| Press room | `press/<locale>/*.md` | frontmatter + markdown |

A blog made five. Anything that wanted to read or edit content — a dashboard,
an export, a search index — had to learn all of them.

They are the same idea: prose or values, authored by a human, localized, and
rendered by a framework the platform does not want to be coupled to. The
differences are cardinality, whether the body is rich, and who may edit. None
of those justifies four loaders.

See `docs/specs/2026-09-19-content-is-one-layer.md`.

## The model

A **collection** is a directory of entries. A **singleton** is a collection
with exactly one. Both live under a locale:

```
content/posts/en/hello.md
content/posts/sr/hello.md
content/landing/en/landing.md
content/landing/sr/landing.md
```

**Same filenames under every locale.** That is the whole reason the directory is
shaped this way: a missing translation becomes a missing *file*, which a build
can see. A language suffix on each filename hides the gap in a listing, and a
per-entry fallback hides it completely.

`content.toml` declares the collections and their schema:

```toml
[collections.posts]
kind   = "collection"
schema = { title = "string", date = "date", summary = "string", tags = "string[]", cover = "media" }
body   = "rich"
route  = "/blog/{slug}"
```

## What fails the build, and why each one

- **A locale with no directory for a collection.** `MISSION.md` 1c: a missing
  translation is a missing artifact, not a fallback. Serving the default
  locale's copy is tempting and wrong — the reader is never told, and they
  quote it.
- **Locales carrying different entries.** A collection with a post in one
  language and not the other is not translated; it is two collections, and the
  gap is invisible from whichever page you are on.
- **A schema field the entry does not carry.** An optional one is written empty
  (`href: ""`); the editor does that for its text, picture and relation fields.
- **A frontmatter field not in the schema.** Almost always a typo, and a typo
  that silently disappears is how a paragraph goes missing with nobody able to
  find it.
- **A body where `body = "none"`, or none where `body = "rich"`.** A collection
  whose entries may go without one says `body_required = false`.
- **A language-free fact that differs between locales.** A `date`,
  `partial-date`, `number` or `boolean` is one fact, so every locale's copy
  must match. Editors keep each language in its own file, which makes changing
  a date in one and not the other easy; the site would then say two things.
- **A date with a time of day.** A date is a day. Midnight UTC written as a
  timestamp (`2026-02-03T00:00:00.000Z`, which Tina saves) reads as that day;
  any other time is refused, because cutting it off could move the date.
- **A generated module that imports a framework.** See below.

Types: `string`, `date`, `number`, `boolean`, `string[]`, and `media` — a
storage key like `press/gallery/icon.png`, which is a string at runtime and an
image picker in the editor. A key is not a URL and not a path in git; see the
product's `docs/media.md`.

Entries are read by `scripts/frontmatter.mjs`, which reads the YAML a writer
actually emits — wrapped scalars and block sequences included, because the
editor writes those. A line-wise `key: value` reader loses a wrapped summary
and turns a list into an empty string, silently.

**Quote a value containing a colon.** `alt: The Acme icon: a white drop` is not
YAML: a plain scalar may not contain `": "`. A lenient reader takes the rest of
the line and everything looks fine, which is how a dozen entries sat in a repo
being read correctly by the deriver and rejected by every other YAML parser,
including the editor's. The reader now says so instead of guessing.

## Authoring a page the product composes

Some pages are assembled rather than written: a credits page from licence
facts, legal pages from the jurisdiction. That is the right default — the facts
are declared once and the page cannot forget one — and the wrong ceiling, since
the wording is then only changeable by editing a message catalogue key by key
or a generator in the platform.

Declare a `pages` collection and let the route prefer it:

```toml
[collections.pages]
kind = "collection"
schema = { title = "string" }
body = "rich"
route = ""          # the route already exists; this is its content
```

`content/pages/<locale>/<slug>.md` then replaces the composed page, **one
language at a time** — a page with no entry in a locale keeps the composed
version in that locale. Seed the entries from what the page already renders, so
an edit starts from the real text rather than a blank document.

What does not move into copy: an obligation. A CC BY attribution or a
disclosure a regulator requires is still required after a rewrite, so say so in
the component that used to render it.

A gallery of brand assets should also declare the surface each one is drawn
for (`tone = "light" | "dark"`): a transparent asset has no background, so the
page has to supply one, and a cream mark on a cream card is an empty rectangle.

A collection can also declare where its images live:

```toml
media = "site/blog"    # keys are this prefix plus a file name, nothing deeper
```

## Framework-agnostic, and checked

`generated/content.ts` is plain data. It imports nothing — not React, not
Svelte, not `next/`. The pipeline asserts this and fails if it ever stops being
true.

That single property is what makes a framework port mechanical. A page normally
holds both the content access and the markup; split them, and moving from
Next.js to SvelteKit is rewriting markup against a data module that does not
change. Keep the split by putting queries in `lib/content.ts` — also
framework-free — and letting components receive data as props.

The test: if a component file is the only thing that has to change to move
frameworks, the split is real.

## Media is content, but it does not live here

Images and downloadable assets belong in object storage, behind the `storage`
adapter contract — `r2` today, swappable by declaration. An entry references
media by key and the renderer resolves it, so the reference survives a change
of vendor.

**The logo is the exception.** It stays a brand primitive in the repository,
because it is derived into the favicon, the manifest, the components and the
press page. A mark in a bucket can be replaced without a commit, which is the
opposite of what a primitive is for.

## Consumers, not parallel mechanisms

`press` is the worked example. Its boilerplate and facts are singletons, its
stories a collection with an `angle` field. A capability that finds itself
writing a second markdown loader should be declaring a collection instead.

`i18n` keeps short UI strings — a message catalog is the right shape for a
button label and the wrong one for a blog post. `legal` keeps generating from
jurisdiction, because it is derived from a fact rather than authored.

## The editor

Built, as the `cms` capability, and built the way this section said to: a *view
over this model*. It reads `content.toml` for the schema, reads and writes
entry files, and stops — you commit. Git stays the store. `fid add cms`, then
`pnpm dev` in `apps/cms` (Keystatic by default, Tina by declaration).

Its config is derived from this declaration, so the editor's fields follow the
schema. Do not hand-edit `apps/cms/keystatic.config.ts` or `apps/cms/tina/`.

A hosted CMS with its own database would become the source of truth instead,
which breaks the property everything here rests on — that the declaration is a file
in the repository and `fid derive --check` can prove the artifact matches it.
A database cannot be checked by CI.

## Rendering a collection

`EntryCards` (`.svelte` under `web-svelte`, `.astro` under `web-astro`,
`entry-cards.tsx` under `web-next`) renders a collection as **one cover story and a grid of the
rest** — the most recent or pinned entry gets a card with room for its
summary, the others get a grid below.

A list of identical cards says every entry is equally worth reading, which is
never true and least true on a blog's front page. With a single entry there is
no grid: a divider with nothing under it reads as a loading failure.

**The whole card is one link.** Not the title with the card inert around it —
a card that responds on one line only is one people click on the wrong part
of, and they conclude the site is broken rather than that the hit target is
small. This is why the "read more" line is a `<span>`: a second link inside
the first would be invalid and would also break the big target.

`entries` and `href` come in from the product. Which collection it is, where
it lives and what the section is called are product facts; the shape of a card
is not.

## Settings that are the same in every language

A link, an id or a form's address is not translated, so it does not belong in a
collection with one copy per language. Put it in `settings.json`, once:

```json
{
  "survey_url": "https://example.test/form",
  "pitch_video": "pitch.mp4",
  "credits": { "maker": "Name" }
}
```

JSON, not TOML: every content editor reads and writes it, and Keystatic cannot
read TOML at all. (`content.toml` is the platform's own declaration, not
content, so it stays TOML.)

`fid derive` exports it from the generated content module as `settings`, typed
as the file is, and the content editor offers it as a form. Nothing is declared
twice: the file is the declaration, and a new key shows up in both on the next
derive.

## Field types beyond the basics

- `partial-date`: a year-only or month-only fact. Empty, a `[PLACEHOLDER]`,
  `YYYY`, `YYYY-MM` or a real day.
- `object[]`: a list of small records (a gallery's image and caption, a
  project's links). Declare each record's shape beside the collection:

```toml
[collections.works]
schema = { links = "object[]" }

[collections.works.objects]
links = { label = "string", url = "string" }
```

An undeclared key inside a record fails the derive the same way an undeclared
field does.

A singleton's file is named after its collection: `content/<name>/<locale>/<name>.md`
