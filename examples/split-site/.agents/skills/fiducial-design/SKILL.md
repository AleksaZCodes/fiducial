---
name: fiducial-design
description: "Anti-default design system — four type roles, corner strategy, annotation marks Use when working on this product's design capability: its declarations, pipelines and generated files."
---

# fiducial:design — Design Skill

This product has the `design` capability. **One declaration, many derivations**
— `MISSION.md` principle 1, applied to taste.

The declaration is `design-system.md` at the product root. Everything visual in
this product is either written there or is a bug.

## Why this capability exists

An interface generated without a design system is not neutral. It has a look,
and the look is always the same one:

| Tell | What it actually is |
|---|---|
| Inter or Geist | the typeface nobody chose |
| A blue or indigo primary with a subtle hover | the accent nobody chose |
| `rounded-xl` on every card and button | the silhouette nobody chose |
| Gradient hero → headline → subheadline → CTA | the layout nobody chose |
| Icon + label sidebar | the navigation nobody chose |
| 64px of padding everywhere | the rhythm nobody chose |

None of these are bad decisions. They are *absent* decisions. Which gives the
one rule this whole capability exists to enforce:

> **Silence in the design system is a decision to use the default.**
> Every constraint you do not write, something else will write for you, and it
> will write the list above.

So `design-system.md` is not documentation of what was built. It is the input.
Write it first, build second.

## Components: start from shadcn/ui, then adapt

**Do not write a Button. Do not write a Dialog.** Run
`npx shadcn@latest add <name>` (or your package manager's runner), then change
the corner and the surface to this product's, and change nothing else.

The reason is not convenience. The parts of a component that are tedious to
write are the parts that are invisible when they are wrong:

- a focus ring that appears for keyboard users and not for mouse users
- `aria-invalid` wired to a visible state
- `disabled` that is unclickable and not merely faded
- icons that do not swallow the click meant for the control
- `render`, so a link that looks like a button is an `<a>` and not a
  `<button>` inside an `<a>` — which is invalid HTML and a real screen-reader
  bug (`<Button render={<a href="/x" />} nativeButton={false}>`)

Nobody re-derives that list from memory and gets all of it. A generated
component that skips them looks finished and is not, and the gap is only found
by someone using a keyboard or a screen reader — which is to say, not by the
person who generated it.

So: upstream for the mechanism, this product for the taste. Every adapted file
must say at its top what it kept from upstream and what it changed, because the
next person to open it needs to know which lines are load-bearing.

This capability ships `button.tsx`, `card.tsx` and `dropdown-menu.tsx` already
adapted. The `components.json` they rely on comes with the web app (`fid add
app next`), and points shadcn at the product's aliases and stylesheet. Add any
further components with the CLI and adapt them the same way.

### The primitive layer is Base UI. Never Radix.

Every React component in a Fiducial product sits on Base UI
(`@base-ui/react`). `components.json` declares a `base-*` style (`base-vega`),
so `npx shadcn add` already writes the Base UI version of each component — do
not change the style to a `radix-*` one, and do not add `radix-ui` or any
`@radix-ui/*` package. One primitive layer means one composition model
(`render`, not `asChild`), one set of state attributes (`data-open`, not
`data-[state=open]`), and one dependency to keep current.

Porting a Radix component: shadcn publishes the mapping —
`npx skills add shadcn/ui@migrate-radix-to-base` — and the short version is
`asChild` → `render` (plus `nativeButton={false}` when it renders a non-button),
`data-[state=open]` → `data-open`, and a menu's `Content` → `Positioner` +
`Popup`.

### Icons come from the library the product chose

The icon library is a choice, declared once as `iconLibrary` in
`apps/web/components.json`: `lucide`, `tabler`, `hugeicons`, `phosphor` or
`remixicon`. `fid add app next --icons <library>` sets it (lucide when
omitted), and both `npx shadcn add` and the platform's own components follow
it. Import icons from that library and no other.

The components this capability ships are written with `<IconPlaceholder>` —
one icon name per library, as shadcn's registry writes them — and `fid add` /
`fid upgrade` rewrite each into an import from the declared library, adding
its package to `apps/web/package.json`. A product file never contains a
placeholder. To switch libraries later:
`npx shadcn migrate icons --from <old> --to <new>` in `apps/web`, then
`fid upgrade`.

### What "adapt" means here, concretely

Under the `chamfer` corner strategy, three changes and no others:

1. `rounded-*` → `.cham` / `.cham-sm`. A chamfer cannot be a border-radius: it
   is a clip plus a fill, because `clip-path` cuts a real border off along the
   diagonal and leaves the corner bare.
2. `bg-*` → `--edge` / `--fill`. On a chamfered box the element's own
   background paints the edge and an inset pseudo-element paints the fill, so a
   `bg-*` utility paints over the border and flattens it to nothing.
3. `shadow-*` → removed. A `clip-path` element cannot cast an outer
   `box-shadow`; the clip removes it. Depth comes from the weighted
   bottom/right edge and the inset top highlight instead.

Under `round`, only the surface tokens differ and upstream's classes mostly
stand as shipped.

### `--edge` and `--fill` are the contract, under every strategy

The shipped button, card and menu name what they are — `.shape-control`,
`.shape-panel` — and set two variables per variant:
`[--edge:var(--primary)] [--fill:var(--primary)]`. The generated `.shape-*`
classes paint those two under **every** strategy: as a clipped edge and an
inset fill under `chamfer`, as a border colour and a background under `round`
and `square`. A component you adapt should do the same, so that changing
`strategy` re-renders it instead of breaking it. `.cham-*` is for one element
you want cut for its own sake, in any product.

### A colour you add is a utility

Any slot in `[light]` — not only the shadcn set — is mapped into Tailwind, so a
product that declares `signal = "…"` writes `text-signal` and `bg-signal`, never
`text-[var(--signal)]`. Add it to the measured pairs if it carries text.

### One typeface, on purpose

`display` and `body` in the same family is refused: it is what an undecided
system produces. A product whose identity is one face declares that it decided:

```toml
one_voice = "The lettering on the device is one squared face."
```

It needs a reason, and it is refused in turn if the two roles later differ —
an exemption nobody removed would excuse the next collapse silently.

## Design skills

Install these once per product. They are the taste and review layer that sits
on top of the mechanism above:

```bash
npx skills add shadcn/ui@shadcn      # component APIs, CLI, composition rules
npx skills add Leonxlnx/taste-skill  # visual design direction
npx skills add 21st-dev/skill        # component exploration and review
```

**They are advisory, and this file outranks them.** They are written for
products with no design system, so they arrive with opinions already decided
here — pill buttons, `rounded-[2rem]` cards, glassmorphism, eyebrow tags, 1px
`#EAEAEA` borders, a named font list. A product whose `design-system.md`
forbids those does not adopt them because a skill asked.

Take from them what is genuinely general: composition, accessibility, spacing
discipline, motion that respects `prefers-reduced-motion`, and the
performance rules for texture and blur. Ignore anything that names a colour, a
radius, a typeface or a silhouette. **Silence in the design system is a
decision to use the default — but a skill's opinion is not the same thing as
the product's decision.**

## The loop

```
design-system.md              ← you edit this: the product's taste, in prose and hex
  ↓  fid derive                (pipeline: design — executor fid-design)
apps/web/src/app/tokens.css   ← generated: never hand-edit
  ↓  imported by globals.css, which is yours
components                    ← read tokens and named steps; never literals
  ↓  node scripts/build-design-system.mjs
design-system/*.html          ← generated gallery: what the system actually looks like
  ↓
fid derive --check            ← fails if tokens.css is missing or stale
```

Prose in `design-system.md` is for people. The fenced ` ```toml fid:<section> `
blocks are what the pipeline parses — `fid:type`, `fid:scale`, `fid:color`,
`fid:contrast`, `fid:shape`. Untagged fences are ignored, so an example snippet
in the prose is never mistaken for a declaration.

Both halves are in one file on purpose. Put the values in `fiducial.toml` and
the reasons in a document, and you have two declarations of the same taste that
disagree the first time either moves. Here the reason sits directly above the
value it explains, and the pipeline reads the same file the person does.

**`tokens.css` is derived; `globals.css` is yours.** The generator owns colours,
the four type roles, the shape scale, the `@theme inline` mapping and one class
per named type step. It does not own your base layer, your imports or your
commentary — a generator that owned the whole stylesheet would delete them on
every run.

The gallery is generated from the app's own stylesheet rather than hand-built,
so it cannot drift into showing a system the product does not have. If a swatch
in the gallery looks wrong, the token is wrong.

## Rule 1 · Name the font, never the category

`"a clean sans-serif"` resolves to Inter. `"a serif"` resolves to Georgia. A
category is not a decision.

This capability ships **four type roles**, not two:

| Role | Var | For |
|---|---|---|
| display | `--type-display` | headlines, wordmarks, numerals meant to be looked at |
| body | `--type-body` | running text — everything a person actually reads |
| script | `--type-script` | annotation, margin notes. **Never body copy, never a heading** |
| mono | `--type-mono` | code, identifiers, tabular figures |

Four rather than the usual sans + mono, because the two-role default cannot
express the thing that most separates a designed page from a generated one:
**the display face is not the body face at a larger size.** If your headline
and your paragraph are the same family, you have a document, not a design.

The script role is the second half of that. It gives the page a voice beside
itself — see Rule 5.

Declare the families in `design-system.md` with exact names and the weights to
load. Bind them once in the app shell; every consumer reads the role.

## Rule 2 · The scale is named, and there is nothing outside it

Ten steps ship: `display h1 h2 h3 subhead body small eyebrow note mono`, each a
class in the marks layer and an entry in `typeScale` from `@fiducial/tokens`.

Use the class. An inline `text-[2.375rem] leading-[1.06]` is a scale step that
exists on one page and nowhere else, and the next page will invent a different
one. If a design genuinely needs an eleventh step, **add it to the scale** —
both places — and then use it.

## Rule 3 · Hex with a role, not a description

`--color-primary: #1D4ED8` — *deep blue, primary actions and links*.
Not "a cool blue". Not "brand blue". The value and what it is for.

Then declare the pairs, in `fid:contrast`. **`fid derive` computes every one of
them and fails if any falls under its minimum.** This is the rule that stopped
being advice: a palette that has never been measured is a palette that fails on
one of its pairs, and it is almost always `muted-foreground`. If a pair fails,
change the colour — not the minimum. The minimum is the requirement, and
derive holds it: a pair's `min` may not go under the WCAG AA floor for its
`kind` — 4.5 for `text` (the default), 3.0 for `large-text` and `non-text`.
A pair that is not body-size text says which it is.

State the prohibitions too. `"No blues or purples anywhere"` is a real
constraint that does real work; "warm palette" is not.

## Rule 4 · Corners are a strategy, not a number

The shadcn slot set has exactly one shape decision in it — `--radius` — which
is why every product built on it has the same silhouette. One variable can say
*how much*; it can never say *what kind*.

So shape is declared as a strategy plus a three-step scale:

```
strategy   round | chamfer | square
panel      cards, dialogs, sections      (taller than ~5rem)
control    buttons, inputs, nav items    (~2.25rem and up)
chip       badges, pills, tags           (~1.75rem and up)
```

Three steps and not one, because under `chamfer` there is a hard geometric
constraint a radius does not have: **a chamfer must stay under half the
element's height**, or the two cuts on one edge meet and the box degenerates
into a lozenge. A chip given the panel corner is not slightly wrong, it is a
different shape. Derive holds it: under `chamfer`, a cut over half the role's
smallest height (panel 2.5rem, control 1.125rem, chip 0.875rem) fails.

`.cham` / `.cham-sm` / `.cham-xs` / `.cham-b` / `.cham-t` in the marks layer
carry the chamfer. They are inert under `round`. `.cham-b` (the nav, cut along
its bottom) and `.cham-t` (the footer, cut along its top) are the page's two
fixed bands. They use `--corner-band` when it is set and fall back to the panel
corner.

`--corner-band` is not a `fid:shape` step. The scale has three steps, and
`fid derive` drops keys it does not know **without an error**, so a
`band = ...` line in `design-system.md` does nothing. Set it in the product's
`globals.css` instead, and record the value and the reason in the changelog.

## Rule 5 · Annotation, with a budget

The marks — `Arrow`, `Circle`, `Underline`, `Bracket`, `Burst`, `Check`,
`Cross`, `Note` — are the one device here that a layout algorithm cannot
imitate. A mark says *someone looked at this and pointed*.

Which is exactly why they are rationed:

> **At most two marks per viewport, and at most one of those `tone="accent"`.**

Three arrows on one screen is a clip-art page, and the device stops meaning
anything the moment it is decoration. The rules that go with it:

1. **Marks are `aria-hidden`.** A mark that points at text is emphasis, not
   information — the text has to carry the meaning alone. `label` exists for
   the rare mark that is genuinely the only thing saying something, and if you
   are reaching for it, ask why the page does not say it in words.
2. **Marks stroke in `--doodle-ink`, never `--foreground`.** An annotation at
   full text contrast is a second headline.
3. **The script face appears in `<Note>` and nowhere else.** Not in a heading,
   not in a button, not in a paragraph. It is a hand in the margin.
4. **Marks overshoot.** A circle that closes exactly is a shape; one that
   overshoots its own start is a gesture. The paths are drawn that way on
   purpose — do not "fix" them.

`fid add component doodle` installs the set.

### The arrow vocabulary

`components/ui/doodle-arrows.tsx` carries fourteen hand-drawn arrows, each with
**one** written meaning: `right`, `rightLong`, `left`, `down`, `downCurve`,
`up`, `upCurl`, `rise`, `loop`, `back`, `dashed`, `bothWays`, `tick`, `cross`.

**Pick by meaning, never by looks.** The set they were cut from has
seventy-seven marks, which is a folder rather than a vocabulary; fourteen with
fixed meanings is a vocabulary. If you are choosing between two because one
looks nicer in the space, the mark is decoration and does not belong on the
page. Two in particular are load-bearing:

- **`dashed` is the only mark allowed beside an unbuilt claim.** A solid arrow
  pointing at a roadmap item asserts it exists.
- **`tick` means a person confirmed it**, not that a system succeeded.

They are **filled outlines, not strokes**, so the `stroke-dasharray` draw used
by the stroked marks does nothing to them. They animate with a directional wipe
instead, and each mark records which end the hand started at. Do not override
that direction to suit a layout: a mark wiped the wrong way reads as footage
run backwards, which undoes the one thing the set is here for.

> **They are CC BY 4.0, and the attribution is not optional.** Read
> `components/ui/LICENSES.md`. The notice has to appear somewhere a *visitor*
> can reach — a colophon or the footer — because a licence file in the source
> tree is invisible to the people the licence protects. The creator's name is
> not yet filled in there; fill it before the site is public.

## Rule 5a · The page is a component too

A library that gives you a button and leaves the page to you stops being
applied exactly where the defaults are strongest. So the page shapes ship too:

```
fid add component sections
```

`Section` `Band` `Eyebrow` `SectionHead` `Hero` `LiveDot` `StepList`
`StatusCard` `CardGrid` `Feature` `FeatureList` `Cta` — each one a shape this
design system has already decided (rhythm, measure, which named step, where the
rule goes), and none of them offering a gradient, a shadow, a hover lift or a
carousel as a prop. A list of negative constraints that the components can
still violate is not a list.

Assemble a landing page from these and it is consistent by construction. If a
page needs a shape that is not here, add it to `design-system.md` first and
then to `sections.tsx` — in that order.

## Rule 5b · The design system governs decks and documents too

Claude Design, Docs and Slides became one interface in September 2026. Claude
now picks the surface from the task rather than the user picking the tool, which
means the same request can come back as a page, a deck or a document — and a
design system that only describes a web page governs one of the three.

The failure this produces is specific and familiar: the website is exactly on
brand and the pitch deck looks like every other pitch deck. That is the original
problem wearing a different hat, and it is worse here, because a deck is the
artifact that goes to people who have never seen the site.

So `design-system.md` declares `fid:surfaces`, and `fid derive` validates it —
a surface that maps to a type step or a colour the declaration does not have is
an error, not a silent fallback.

```toml
[slides]
title       = "display"
body        = "subhead"        # not "body" — see below
canvas      = "1280x720"
max_points  = 4
chart_order = ["chart-1", "chart-2", "chart-3", "chart-4", "chart-5"]
never       = ["a gradient title slide", "an icon beside every bullet"]
```

Three things this gets right that a deck otherwise gets wrong:

1. **Slide body is a larger step than page body.** A slide is read from three
   metres away, a page from forty centimetres. Reusing one step for both is the
   single most common way a deck built from a web design system comes out
   unreadable — and it is invisible on the laptop it was built on.
2. **`max_points` is a number.** "One idea per slide" is advice, and advice
   loses to a bullet list that felt like it needed six items.
3. **`chart_order` may only name declared colours.** A chart needing one more
   series than the palette has is exactly where a sixth colour gets invented.
   Declaring the order means the sixth series is a conversation, not an
   accident.

The global **Not this** list applies to every surface. `never` on a surface is
what is *additionally* forbidden there.

### Publishing the system to Claude Design

The gallery is not only a page to look at. Uploaded to a claude.ai design-system
project, it is what Claude Design builds *from*: it reads the components,
checks its output against them, and corrects before you see it. The `@dsCard`
marker on each preview's first line is what puts it in the Design System pane.

```
fid design           list the cards, check both failure modes
fid design --check   the CI gate
fid design --plan    the write set, for /design-sync to publish
/design-sync         the upload itself
```

`fid design` does not upload — that needs a claude.ai authorization a CLI cannot
hold, and a `push` that does not push is worse than no command. What it owns is
the half that fails silently:

- **The gallery is rebuilt separately from `fid derive`.** Run the derive and
  skip the rebuild, and the published swatches describe a palette the product no
  longer has. Nothing else catches this: the app builds fine either way.
- **A preview with no card marker uploads and then is not there.** That reads
  as a dropped file rather than a malformed one, so it gets debugged in the
  wrong place.

Uploading a new `tokens.css` also re-derives the project's adherence config —
the rules that flag a raw hex or a raw `px` in generated output as "use a
design-system token". Leave a stale `tokens.css` up there and that linter goes
on enforcing token names the product has renamed.

### Brand as a skill

This capability installs `SKILL.md` as an Agent Skill, which is the same
mechanism Claude uses to keep presentations and documents on brand — a brand
skill activates automatically whenever a presentation, document or spreadsheet
is created, without being asked for. That is why the declaration lives next to
the skill rather than only in the repository's CSS: the CSS governs the app, and
the skill governs everything else the product ever has to hand someone.

## Rule 5c · The tells are in the copy, not only the CSS

A page can pass every rule above — exact families, named steps, measured
contrast — and still read as generated, because the giveaway is usually the
*writing* and the section furniture around it.

The eyebrow is the clearest case. `PRINCIPLE` in tracked-out caps above a
heading is a pattern that appears on essentially every generated landing page,
and it almost never carries information: the heading underneath already says
what the section is. It survives because it looks like design. **Do not put a
label above a heading unless the label says something the heading does not.**

This capability shipped `type-eyebrow` as a scale step and used it on six
sections of a real product. That was wrong, and the step stays only because a
genuine category label — a status, a date, a document class — is a real thing;
it is no longer the default furniture of a section.

The rest of the list, all of which are copy rather than CSS:

- **A heading that names the section instead of making a claim.** "How it
  works" is a table-of-contents entry. "Two channels must agree before anyone
  is called" is the section.
- **The three-part hero**: headline, one-sentence restatement, two buttons. If
  the subtitle only rephrases the headline, delete one of them.
- **Sentences built from "seamlessly", "robust", "powerful", "cutting-edge",
  "leverage", "empower", "revolutionize".** None of them survive the question
  *what would be different if the opposite were true?*
- **Tricolon everywhere** — "faster, simpler, safer". One adjective that is
  true beats three that rhyme.
- **A number with no unit or date.** "99.9% accurate" is a claim; "99.9%
  accurate, measured on 1,400 events over six weeks" is a fact.
- **Symmetry that the content does not have.** Four features because four fits
  the grid, when there are three.

The test: read a section aloud and ask what a competitor could not also say. If
the answer is nothing, the section is decoration no matter how well it is set.

## Rule 6 · Write the negative constraints

The most useful half of a design system is the half that says what the product
does *not* do, because that is the half a default cannot fill in.

`design-system.md` has a **Not this** section. Fill it. Real examples:

```
This product does not use:
  · full-bleed hero with centred text over a gradient
  · icon-grid feature sections
  · testimonial carousels
  · three-column link-list footers
  · pill-shaped anything
  · multi-layer shadows — one flat shadow or none
Instead: editorial column, long measure, pull quotes, inline figures,
         section bands separated by a rule rather than by whitespace alone.
```

Also name the anti-references. "Not Stripe-lookalike, not startup-modern, not
glassmorphism" is a constraint an agent and a person can both act on.

## Rule 7 · Test on one component before a page

Before generating a screen, generate a single component in all its states and
check it against the declaration: exact hex, exact corner, exact type step, no
invented gradient, no invented shadow. A design system that has only ever been
applied to a whole page has not been tested — the errors are hiding in the
composition.

## Rule 8 · The changelog is part of the declaration

`design-system.md` ends with a dated changelog. A visual decision that changed
without a line there is a decision the next person will change back.

```
## Changelog
- 2026-09-17 · Split type into four roles; body moved off the display face.
- 2026-09-17 · Corner strategy chamfer; --radius forced to 0.
```

## What this capability installs

| Path | Is |
|---|---|
| `design-system.md` | **the declaration** — product-owned, edit freely |
| `pipelines/design.toml` | the derivation: `design-system.md` → `tokens.css`, `design/tokens.json`, `registry.json`, gated by `fid derive --check` |
| `apps/web/src/app/marks.css` | the mechanism: chamfer, marks, outline and frosted surfaces. Reads tokens, declares none |
| `scripts/build-design-system.mjs` | generates the gallery from the app's own stylesheet |

And after the first `fid derive`:

| Path | Is |
|---|---|
| `apps/web/src/app/tokens.css` | **generated** — guard-blocked, rewritten every derive |
| `design/tokens.json` | **generated** — the same tokens in the W3C Design Tokens format, for Figma, Style Dictionary and Tokens Studio |
| `registry.json` | **generated**, at the product root where shadcn reads a GitHub repository as a registry: the theme, a `system` item (`tokens.css`, `marks.css`), one `registry:ui` item per component in `apps/web/src/components/ui`, and `base` (shadcn's `registry:base`) that pulls in all of it. Another product adopts the whole system with `npx shadcn add @<product>/base` after registering the namespace in its own `[design.registries]`, or with `npx shadcn add owner/repo/base` when `[design] github = "owner/repo"` is declared and the repository is public. No `fid`, no hosting; `npx shadcn build` is only for serving the JSON from a static host |

`[design.registries]` in `fiducial.toml` names the registries this product
installs from (`"@acme" = "https://acme.example/r/{name}.json"`). `fid derive`
copies it into `apps/web/components.json`, where shadcn reads it — add a
registry there by editing `fiducial.toml`, not the copy.

`marks.css` assumes the Next.js layout `web-next` scaffolds. A SvelteKit
product moves it to `apps/web/src/marks.css` and imports it from there — the
declaration does not move, only where the mechanism lands.

## What this capability does not do

It does not derive your components. `fid:contrast` catches a palette that fails
its own rule, and `fid derive --check` catches a stylesheet that has drifted
from the declaration — but nothing here can catch a component that hardcodes
`#B85207` instead of reading `--primary`, or one that sets
`text-[2.375rem]` instead of using a named step. That is what Rule 7 is for:
test on one component, and look at what it actually emitted.

It does not derive the font loading. `fid:type` names the families and the
weights; wiring them into `next/font` or `@font-face` and binding the
`--font-*` variables is still yours, and the `var` field on a role is how you
tell the generator what you called them.

## The React stubs are scoped to React products

`button.tsx`, `card.tsx`, `dropdown-menu.tsx`, `doodle-arrows.tsx` and
`components.json` install under `for/web-next/`, which means they arrive in a
Next.js product and **not** in a SvelteKit one.

They used to install unconditionally. A SvelteKit product therefore received
four `.tsx` files nothing in it could import, recorded in `fiducial.lock` as
platform-owned — so `fid doctor` then *required* the continued presence of
dead code, and deleting it failed the gate. The only way out was a documented
workaround in the product.

A Svelte product gets its primitives from `fid add component <name>
--framework svelte`, and the platform's Svelte components use `bits-ui`
directly rather than a copied UI kit — a capability template may depend on a
package, never on another capability's copied file.

## Layering

Sticky chrome (a header, a footer bar) sits at `z-50`. Anything that opens over
the page (a menu, a popover, the language picker's list) takes `--z-overlay`
(1000, declared in `marks.css`), which clears the header and the z-100 grain.

Put it on the **positioner**, not the popup. A Base UI popup is wrapped in a
positioner, and the positioner is the element that is placed; a `z-index` on the
popup inside it does nothing, the positioner stays at `auto`, and the list
paints under a sticky header. That is how a menu once slid under the navbar.
The shipped dropdown menu and the language picker already do this; follow them
for any new overlay.
