import { provisionable } from "../generated/address.generated";

export interface HostnameEnv {
  CLOUDFLARE_API_TOKEN: string;
  CLOUDFLARE_ZONE_ID: string;
}

export async function claim(env: HostnameEnv, hostname: string): Promise<Response> {
  if (!provisionable(hostname)) {
    return new Response("that hostname cannot be provisioned", { status: 422 });
  }
  return fetch(
    `https://api.cloudflare.com/client/v4/zones/${env.CLOUDFLARE_ZONE_ID}/custom_hostnames`,
    {
      method: "POST",
      headers: {
        authorization: `Bearer ${env.CLOUDFLARE_API_TOKEN}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({
        hostname,
        ssl: { method: "txt", type: "dv" },
      }),
    },
  );
}
