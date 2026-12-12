// The `[cms] media_field = "library"` picture field.
//
// Keystatic's own image field owns where a file lives: it moves the picture
// under the entry's folder on save and rewrites the stored value. A product
// whose values are paths it chose, or that carry a focus point
// (`/images/x.webp?focus=30,40`), loses both. This field stores a string and
// writes it back exactly as it was unless the person changes it. Uploading and
// browsing go through `app/api/media`.
import type { BasicFormField } from "@keystatic/core";
import { PictureInput, type PictureOptions } from "./picture-input";

export function picture(options: PictureOptions): BasicFormField<string> {
  const text = (value: unknown) => (typeof value === "string" ? value : "");
  return {
    kind: "form",
    label: options.label,
    Input: (props) => <PictureInput {...props} {...options} />,
    defaultValue: () => "",
    parse: text,
    // Written even when empty: the content layer requires every declared field.
    serialize: (value) => ({ value }),
    validate: (value) => value,
    reader: { parse: text },
  };
}
