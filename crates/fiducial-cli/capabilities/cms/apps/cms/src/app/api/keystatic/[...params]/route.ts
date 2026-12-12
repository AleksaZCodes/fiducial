import { makeRouteHandler } from "@keystatic/next/route-handler";
import config, { media } from "../../../../../keystatic.config";
import { shrinkSave } from "../../../../media/shrink";

const handler = makeRouteHandler({ config });

export const GET = handler.GET;

export async function POST(request: Request): Promise<Response> {
  const save = new URL(request.url).pathname.endsWith("/api/keystatic/update");
  return handler.POST(save ? await shrinkSave(request, media) : request);
}
