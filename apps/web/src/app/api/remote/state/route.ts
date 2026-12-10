import { forward } from "../_proxy";
export const runtime = "nodejs";
export const dynamic = "force-dynamic";
export async function GET(req: Request) { return forward(req, "state", "GET"); }
