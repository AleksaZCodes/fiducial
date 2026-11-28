import handler, { createServerEntry } from "@tanstack/react-start/server-entry";
import { framedBy } from "./security.generated";

// A workbench previews this product in a frame. Only a dev server started with
// VITE_FIDUCIAL_FRAME_ANCESTORS allows it, and `import.meta.env.DEV` is false in a
// production build, so the variable is never read there.
const headers = framedBy(
  import.meta.env.DEV ? import.meta.env.VITE_FIDUCIAL_FRAME_ANCESTORS : undefined,
);

// Start's own handler, with the security headers set on every response.
export default createServerEntry({
  async fetch(request, opts) {
    const response = await handler.fetch(request, opts);
    // A handler's response can be immutable (a redirect, a cached one), so the
    // headers go on a copy.
    const out = new Response(response.body, response);
    for (const [name, value] of headers) out.headers.set(name, value);
    return out;
  },
});
