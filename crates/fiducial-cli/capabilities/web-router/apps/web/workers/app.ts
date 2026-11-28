import { createRequestHandler } from "react-router";
import { framedBy } from "../app/security.generated";

const requestHandler = createRequestHandler(
  () => import("virtual:react-router/server-build"),
  import.meta.env.MODE,
);

// A workbench previews this product in a frame. Only a dev server started with
// VITE_FIDUCIAL_FRAME_ANCESTORS allows it, and `import.meta.env.DEV` is false in a
// production build, so the variable is never read there.
const headers = framedBy(
  import.meta.env.DEV ? import.meta.env.VITE_FIDUCIAL_FRAME_ANCESTORS : undefined,
);

export default {
  async fetch(request) {
    const response = await requestHandler(request);
    // A handler's response can be immutable (a redirect, a cached one), so the
    // headers go on a copy.
    const out = new Response(response.body, response);
    for (const [name, value] of headers) out.headers.set(name, value);
    return out;
  },
} satisfies ExportedHandler<Env>;
