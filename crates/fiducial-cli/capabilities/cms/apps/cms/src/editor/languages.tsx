// The way from an entry to the same entry in another language. Keystatic holds
// each language as a collection of its own and has no view of the two together,
// so this is a field that stores nothing and links to `app/compare`.
import type { BasicFormField } from "@keystatic/core";
import { LanguageLinks, type LanguageOptions } from "./language-links";

export function languages(options: LanguageOptions): BasicFormField<null> {
  return {
    kind: "form",
    label: "Other languages",
    Input: () => <LanguageLinks {...options} />,
    defaultValue: () => null,
    parse: () => null,
    // Undefined is left out of the file.
    serialize: () => ({ value: undefined }),
    validate: () => null,
    reader: { parse: () => null },
  };
}
