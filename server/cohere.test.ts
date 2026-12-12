import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  SAMPLE_RATE,
  cohereKey,
  cohereLanguages,
  transcribeCohere,
  wavFromFloat32,
} from "./voice/cohere.ts";
import { COHERE_STT_CURATED, COHERE_STT_ENDPOINT, COHERE_STT_MODEL } from "./voice/cohere-shared.ts";

afterEach(() => {
  vi.unstubAllGlobals();
  delete process.env.COHERE_API_KEY;
});

describe("cohere contract", () => {
  it("names the cloud model, endpoint and the model card's 14 languages", () => {
    expect(COHERE_STT_MODEL).toBe("cohere-transcribe-2.0-nano");
    expect(COHERE_STT_ENDPOINT).toBe("https://api.cohere.com/v2/audio/transcriptions");
    expect([...COHERE_STT_CURATED].sort()).toEqual(
      ["ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh"],
    );
    // Korean is what the Maya voice loop speaks; guard it specifically.
    expect(cohereLanguages()).toContain("ko");
    // These were invented in an earlier draft and are NOT in the model card.
    for (const wrong of ["hi", "uk", "ru"]) expect(cohereLanguages()).not.toContain(wrong);
  });

  it("reads the key from the environment, trimmed, or null", () => {
    delete process.env.COHERE_API_KEY;
    expect(cohereKey()).toBeNull();
    process.env.COHERE_API_KEY = "  sk-test  ";
    expect(cohereKey()).toBe("sk-test");
    process.env.COHERE_API_KEY = "   ";
    expect(cohereKey()).toBeNull();
  });
});

describe("wavFromFloat32", () => {
  it("writes a mono 16 kHz 16-bit RIFF header and converts samples", () => {
    const wav = wavFromFloat32(new Float32Array([0, 0.5, -0.5, 1, -1]));
    const view = new DataView(wav.buffer);
    const str = (o: number) => String.fromCharCode(...wav.slice(o, o + 4));
    expect([str(0), str(8), str(12), str(36)]).toEqual(["RIFF", "WAVE", "fmt ", "data"]);
    expect(view.getUint16(20, true)).toBe(1); // PCM
    expect(view.getUint16(22, true)).toBe(1); // mono
    expect(view.getUint32(24, true)).toBe(SAMPLE_RATE);
    expect(view.getUint16(34, true)).toBe(16); // bits
    expect(view.getUint32(40, true)).toBe(10); // 5 samples * 2 bytes
    expect(view.getUint32(4, true)).toBe(36 + 10);
    expect(wav.length).toBe(44 + 10);
    // Two bytes per sample: 44, 46, 48, 50, 52.
    expect(view.getInt16(44, true)).toBe(0);
    expect(view.getInt16(46, true)).toBe(16383); // 0.5 * 0x7fff, truncated
    expect(view.getInt16(48, true)).toBe(-16384); // -0.5 * 0x8000
    expect(view.getInt16(50, true)).toBe(0x7fff); // clipped
    expect(view.getInt16(52, true)).toBe(-0x8000);
  });
});

describe("transcribeCohere (cloud)", () => {
  it("refuses without a key before any request", async () => {
    const fetchSpy = vi.fn();
    vi.stubGlobal("fetch", fetchSpy);
    await expect(transcribeCohere(new Float32Array(16), "ko")).rejects.toThrow("cohere-key-missing");
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it("posts multipart (model, language, WAV file) and returns the text", async () => {
    process.env.COHERE_API_KEY = "test-key";
    let seen: { url: string; init: RequestInit } | null = null;
    vi.stubGlobal("fetch", vi.fn(async (url: string, init: RequestInit) => {
      seen = { url, init };
      return new Response(JSON.stringify({ text: "  안녕하세요  " }), { status: 200 });
    }));
    await expect(transcribeCohere(new Float32Array(1600), "ko")).resolves.toEqual({ text: "안녕하세요" });
    expect(seen!.url).toBe(COHERE_STT_ENDPOINT);
    expect((seen!.init.headers as Record<string, string>).Authorization).toBe("Bearer test-key");
    const form = seen!.init.body as FormData;
    expect(form.get("model")).toBe(COHERE_STT_MODEL);
    expect(form.get("language")).toBe("ko");
    expect(form.get("file")).toBeInstanceOf(Blob);
  });

  it("surfaces a non-2xx status without echoing the key", async () => {
    process.env.COHERE_API_KEY = "secret-key";
    vi.stubGlobal("fetch", vi.fn(async () => new Response("rate limited", { status: 429 })));
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.toThrow(/Cohere transcribe 429/);
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.not.toThrow(/secret-key/);
  });

  it("rejects audio longer than 60 s", async () => {
    process.env.COHERE_API_KEY = "test-key";
    const tooLong = new Float32Array(60 * SAMPLE_RATE + 1);
    await expect(transcribeCohere(tooLong, "en")).rejects.toThrow(/longer than 60 s/);
  });
});

describe("the loop's endpoints are wired", () => {
  it("index.js mounts STT and TTS and imports the cohere module", () => {
    const src = readFileSync(fileURLToPath(new URL("./index.js", import.meta.url)), "utf8");
    expect(src).toContain("/api/voice/stt");
    expect(src).toContain("/api/voice/tts");
    expect(src).toContain("./voice/cohere.ts");
    // The STT route must take raw PCM, not JSON, or Float32 audio never arrives.
    expect(src).toMatch(/express\.raw\(\{[^}]*type:\s*'\*\/\*'/);
  });
});
