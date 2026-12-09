// Real-binary consistency probe: spawn the actual openlive-cu helper (Rust)
// exactly as services/agent/src/computer/helper.ts does — NDJSON over the
// local socket, token from a 0600 file — and check the wire contract the TS
// client relies on: handshake.protocol == 1, refused before auth, method
// table coverage, and error codes.
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

const HELPER = process.argv.slice(2)[0] ||
  "native/openlive-cu/dist/OpenLive Computer Use.app/Contents/MacOS/openlive-cu";

const dir = mkdtempSync(join(tmpdir(), "olcu-probe-"));
const socketPath = join(dir, "s.sock");
const tokenFile = join(dir, "token");
const token = randomBytes(24).toString("base64url");
writeFileSync(tokenFile, token, { mode: 0o600 });

const child = spawn(HELPER, ["--socket", socketPath, "--token-file", tokenFile], {
  env: { ...process.env, OPENLIVE_CU_DISCLAIM: "0", OPENLIVE_CU_OWN_ROOT: process.cwd() },
});

const results = [];
const check = (name, ok, detail) => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  — ${detail}` : ""}`);
};

const connect = () => new Promise((resolve, reject) => {
  let tries = 0;
  const tick = () => {
    const sock = net.connect(socketPath, () => resolve(sock));
    sock.on("error", () => {
      sock.destroy();
      if (++tries > 100) reject(new Error(`socket never appeared: ${socketPath}`));
      else setTimeout(tick, 30);
    });
  };
  tick();
});

const call = (sock, id, method, params, useToken = token, timeoutMs = 4000) => new Promise((resolve) => {
  const timer = setTimeout(() => {
    sock.off("data", onLine);
    resolve({ id, ok: false, timedOut: true });
  }, timeoutMs);
  const onLine = (buf) => {
    for (const line of buf.toString().split("\n")) {
      if (!line.trim()) continue;
      let obj;
      try { obj = JSON.parse(line); } catch { continue; }
      if (obj.id !== id) continue;
      clearTimeout(timer);
      sock.off("data", onLine);
      resolve(obj);
      return;
    }
  };
  sock.on("data", onLine);
  sock.write(`${JSON.stringify({ id, token: useToken, method, params })}\n`);
});

try {
  // 2) Refused before auth, with the right code. Run it BEFORE the good
  //    connection exists: serve.rs ends the connection (Ended::Stranger) on a
  //    bad token, and a still-listening connection would take the reply.
  const sockBad = await connect();
  const bad = await call(sockBad, 1, "handshake", {}, "wrong-token");
  check("unauthorized request is refused with code=unauthorized",
    bad.ok === false && bad.error?.code === "unauthorized", JSON.stringify(bad.error));
  try { sockBad.destroy(); } catch { /* server already closed it */ }

  // 3) Authenticated handshake (fresh connection).
  const sock = await connect();
  const hello = await call(sock, 2, "handshake", {});
  check("handshake ok", hello.ok === true, JSON.stringify(hello.result ?? hello.error));
  check("handshake.protocol === PROTOCOL(1)", hello.result?.protocol === 1, `got ${hello.result?.protocol}`);
  check("handshake has version/platform/ready/pid",
    typeof hello.result?.version === "string" && typeof hello.result?.platform === "string" &&
    typeof hello.result?.ready === "boolean" && typeof hello.result?.pid === "number",
    JSON.stringify(hello.result));

  // 3) Every method the TS tools layer sends must be recognised (not unknown_method).
  const tsMethods = [
    "getAppState", "listApps", "listWindows", "click", "performSecondaryAction",
    "setValue", "pasteText", "typeText", "pressKey", "hotkey", "scroll",
    "move", "mouseDown", "mouseUp", "drag", "permissions", "requestPermission",
  ];
  let id = 100;
  const unknown = [];
  for (const m of tsMethods) {
    const r = await call(sock, id++, m, {}, token);
    if (!r.ok && r.error?.code === "unknown_method") unknown.push(m);
  }
  check("all TS-level methods are known to the helper", unknown.length === 0,
    unknown.length ? `unknown: ${unknown.join(", ")}` : `${tsMethods.length} methods`);

  // 4) Top-level argument validation: a non-string `key` for pressKey is
  //    rejected by argument parsing (invalid_argument) before any window work,
  //    regardless of what the frontmost app is.
  const ia = await call(sock, 500, "pressKey", { key: 123 }, token);
  check("wrong-typed argument (key:123) -> invalid_argument",
    ia.ok === false && ia.error?.code === "invalid_argument", JSON.stringify(ia.error));

  // 5) Unknown method -> unknown_method (contract for typos).
  const um = await call(sock, 501, "definitelyNotAMethod", {}, token);
  check("unknown method -> unknown_method", um.ok === false && um.error?.code === "unknown_method",
    JSON.stringify(um.error));

  // 6) Response envelope: one JSON line, {id, ok, result|error}.
  check("responses carry id + ok and result/error", "id" in hello && "ok" in hello &&
    ("result" in hello || "error" in hello), JSON.stringify(hello));

  try { sock.destroy(); } catch { /* ignore */ }

  const failed = results.filter((r) => !r.ok);
  console.log(`\n${results.length - failed.length}/${results.length} checks passed`);
  if (failed.length) process.exitCode = 1;
} catch (err) {
  console.error("PROBE ERROR:", err.message);
  process.exitCode = 2;
} finally {
  try { child.kill("SIGTERM"); } catch { /* already gone */ }
  setTimeout(() => { try { rmSync(dir, { recursive: true, force: true }); } catch { /* best effort */ } }, 200);
}
