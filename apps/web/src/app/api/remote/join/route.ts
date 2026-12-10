import { forward } from "../_proxy";
export const runtime = "nodejs";
export const dynamic = "force-dynamic";
// 상대 ID/비밀번호로 접속. 엔진(Rust ol-server)이 `slipstream connect` 를 실행한다.
export async function POST(req: Request) { return forward(req, "join", "POST"); }
