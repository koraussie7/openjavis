import { afterEach, describe, expect, it, vi } from "vitest";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// wavFromFloat32 is pure; transcribeCohere is exercised through a stubbed fetch,
// so no request ever leaves the machine and no key is needed.
let dir: string;
dir = mkdtempSync(join(tmpdir(), "ol-cohere-"));
process.env.OPENLIVE_HOME = dir;
const { wavFromFloat32, transcribeCohere, cohereKey } = await import("./cohere.ts");

afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });
process.on("exit", () => { delete process.env.OPENLIVE_HOME; rmSync(dir, { recursive: true, force: true }); });

describe("wavFromFloat32", () => {
  it("writes a mono 16 kHz 16-bit RIFF header for the samples", () => {
    const wav = wavFromFloat32(new Float32Array([0, 0.5, -0.5, 1, -1]));
    const view = new DataView(wav.buffer);
    const str = (o: number) => String.fromCharCode(...wav.slice(o, o + 4));
    expect([str(0), str(8), str(12), str(36)]).toEqual(["RIFF", "WAVE", "fmt ", "data"]);
    expect(view.getUint16(20, true)).toBe(1);       // PCM
    expect(view.getUint16(22, true)).toBe(1);       // mono
    expect(view.getUint32(24, true)).toBe(16_000);  // sample rate
    expect(view.getUint16(34, true)).toBe(16);      // bits
    expect(view.getUint32(40, true)).toBe(10);      // 5 samples * 2 bytes
    expect(view.getUint32(4, true)).toBe(36 + 10);  // RIFF size
    expect(wav.length).toBe(44 + 10);
    // -1..1 maps to the Int16 range; 1 clips to the positive maximum.
    expect(view.getInt16(44, true)).toBe(0);        // sample 0: 0
    expect(view.getInt16(46, true)).toBe(16383);    // sample 1: 0.5 * 0x7fff, truncated
    expect(view.getInt16(48, true)).toBe(-16384);   // sample 2: -0.5 * 0x8000
    expect(view.getInt16(50, true)).toBe(0x7fff);   // sample 3: clipped to +max
    expect(view.getInt16(52, true)).toBe(-0x8000);  // sample 4: clipped to -max
  });
});

describe("transcribeCohere", () => {
  it("fails fast, without a request, when no key is saved", async () => {
    const fetchSpy = vi.fn();
    vi.stubGlobal("fetch", fetchSpy);
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.toThrow("cohere-key-missing");
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it("posts multipart (model, language, wav file) and returns the text", async () => {
    // The key is read from a secret setting; the env fallback is what this test uses.
    process.env.COHERE_API_KEY = "test-key";
    expect(cohereKey()).toBe("test-key");
    let seen: { url: string; init: RequestInit } | null = null;
    vi.stubGlobal("fetch", vi.fn(async (url: string, init: RequestInit) => {
      seen = { url, init };
      return new Response(JSON.stringify({ text: "  안녕하세요  " }), { status: 200 });
    }));
    const heard = await transcribeCohere(new Float32Array(1600), "ko");
    expect(heard).toEqual({ text: "안녕하세요" });
    expect(seen!.url).toBe("https://api.cohere.com/v2/audio/transcriptions");
    expect((seen!.init.headers as Record<string, string>).Authorization).toBe("Bearer test-key");
    const form = seen!.init.body as FormData;
    expect(form.get("model")).toBe("cohere-transcribe-2.0-nano");
    expect(form.get("language")).toBe("ko");
    expect(form.get("file")).toBeInstanceOf(Blob);
    delete process.env.COHERE_API_KEY;
  });

  it("surfaces a non-2xx status without echoing the key", async () => {
    process.env.COHERE_API_KEY = "secret-key";
    vi.stubGlobal("fetch", vi.fn(async () => new Response("rate limited", { status: 429 })));
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.toThrow(/Cohere transcribe 429/);
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.not.toThrow(/secret-key/);
    delete process.env.COHERE_API_KEY;
  });
});
