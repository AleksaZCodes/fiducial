"use client";

import { useEffect, useState } from "react";

export type LanguageOptions = {
  /** The locale of the form this is in. */
  current: string;
  /** Every locale, with the name shown for it. */
  names: Record<string, string>;
};

export function LanguageLinks({ current, names }: LanguageOptions) {
  const [path, setPath] = useState("");
  const [framed, setFramed] = useState(true);
  // Read after every render: Keystatic moves between entries without a reload.
  useEffect(() => {
    setPath(window.location.pathname);
    setFramed(window.self !== window.top);
  });

  // Inside the side-by-side view the other language is already on screen.
  const here = new RegExp(`/(collection|singleton)/(\\w+)_${current}(?=/item/|$)`);
  if (framed || !here.test(path)) return null;

  return (
    <p style={{ display: "flex", flexWrap: "wrap", gap: "1rem", margin: 0, font: "14px system-ui" }}>
      {Object.entries(names)
        .filter(([locale]) => locale !== current)
        .map(([locale, name]) => {
          const other = path.replace(here, `/$1/$2_${locale}`);
          // The declared order, so the default language is always on the left.
          const order = Object.keys(names);
          const [left, right] =
            order.indexOf(locale) < order.indexOf(current) ? [other, path] : [path, other];
          const pair = new URLSearchParams({ left, right });
          return (
            <a key={locale} href={`/compare?${pair}`} style={{ color: "inherit" }}>
              Side by side with {name}
            </a>
          );
        })}
    </p>
  );
}
