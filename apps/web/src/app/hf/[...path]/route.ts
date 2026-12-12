// Server-side Hugging Face proxy so phones that cannot reach huggingface.co
// (Private Relay / VPN / ad-blocking DNS) can still download the voice models.
// Streams the file through, preserving Range + status so transformers.js and
// the model worker's cache behave exactly as if they hit the hub directly.
export const runtime = "nodejs";
export const dynamic = "force-dynamic";

const HF = "https://huggingface.co";

async function forward(req: Request, path: string[]) {
  const url = `${HF}/${path.join("/")}${new URL(req.url).search}`;
  const headers: Record<string, string> = {};
  const range = req.headers.get("range");
  if (range) headers["range"] = range;
  const accept = req.headers.get("accept");
  if (accept) headers["accept"] = accept;
  // Follow HF's redirect to the CDN ourselves so the browser only ever talks to us.
  const r = await fetch(url, { headers, redirect: "follow" });
  const out = new Headers();
  for (const h of ["content-type", "content-length", "content-range", "accept-ranges", "etag", "last-modified"]) {
    const v = r.headers.get(h);
    if (v) out.set(h, v);
  }
  out.set("access-control-allow-origin", "*");
  out.set("cache-control", "public, max-age=31536000, immutable");
  return new Response(r.body, { status: r.status, headers: out });
}

export async function GET(req: Request, ctx: { params: Promise<{ path: string[] }> }) {
  const { path } = await ctx.params;
  return forward(req, path);
}
export async function HEAD(req: Request, ctx: { params: Promise<{ path: string[] }> }) {
  const { path } = await ctx.params;
  return forward(req, path);
}
