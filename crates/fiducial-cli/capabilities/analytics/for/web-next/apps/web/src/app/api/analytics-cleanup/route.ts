import { type AnalyticsDb, cleanupAnalyticsEvents } from "@/generated/analytics-retention";
import { getCloudflareContext } from "@opennextjs/cloudflare";
import { type NextRequest, NextResponse } from "next/server";

export async function POST(req: NextRequest): Promise<NextResponse> {
  const secret = req.headers.get("x-cron-secret");
  const expected = (process.env as unknown as { ANALYTICS_CRON_SECRET?: string })
    .ANALYTICS_CRON_SECRET;
  if (!expected || secret !== expected) {
    return NextResponse.json({ error: "forbidden" }, { status: 403 });
  }

  // Bindings live on the Workers env, not on the request or process.env.
  const db = (getCloudflareContext().env as { DB?: AnalyticsDb }).DB;
  if (!db) {
    return NextResponse.json({ deleted: 0, note: "no D1 binding" });
  }

  const deleted = await cleanupAnalyticsEvents(db);
  return NextResponse.json({ deleted });
}
