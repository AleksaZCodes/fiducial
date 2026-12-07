import { getCloudflareContext } from "@opennextjs/cloudflare";
import { type NextRequest, NextResponse } from "next/server";

export const dynamic = "force-dynamic";

interface WorkerEnv {
  BACKUP_TOKEN?: string;
  DB?: { dump(): Promise<ArrayBuffer> };
  BUCKET?: { put(key: string, value: ArrayBuffer | ReadableStream): Promise<void> };
}

export async function POST(req: NextRequest): Promise<NextResponse> {
  // Bindings live on the Workers env; process.env only carries strings.
  const env = getCloudflareContext().env as WorkerEnv;

  // Fail closed: without BACKUP_TOKEN nobody may trigger a dump.
  const token = env.BACKUP_TOKEN;
  if (!token || req.headers.get("authorization") !== `Bearer ${token}`) {
    return NextResponse.json({ error: "Unauthorized" }, { status: 401 });
  }

  if (!env.DB) {
    return NextResponse.json({ error: "DB binding not available" }, { status: 500 });
  }
  if (!env.BUCKET) {
    return NextResponse.json({ error: "BUCKET binding not available" }, { status: 500 });
  }

  const dump = await env.DB.dump();
  const date = new Date().toISOString().slice(0, 10);
  const key = `backup/${date}.sql`;
  await env.BUCKET.put(key, dump);

  return NextResponse.json({ ok: true, key, bytes: dump.byteLength });
}
