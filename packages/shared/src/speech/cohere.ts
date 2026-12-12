// Cohere Transcribe 2.0 Nano, the API speech-to-text engine of the STT stage.
// The agent calls it (services/agent/src/voice/cohere.ts); the web offers it in
// Settings (apps/web/src/lib/live/pipelineConfig.ts) and reads the same facts
// from here, so the id, endpoint and languages cannot drift apart.
//
//   POST https://api.cohere.com/v2/audio/transcriptions
//   Authorization: Bearer <key>
//   multipart/form-data: model=cohere-transcribe-2.0-nano, language=<code>, file=speech.wav
//   -> { text: "..." }
//
// It is a file-upload model, not a streaming socket: the agent accumulates the
// utterance's 16 kHz Float32 PCM, wraps it in a WAV, and posts it once at the
// end of the turn. Cohere lists its transcription languages as 14 (English,
// Spanish, French, German, Italian, Portuguese, Korean, Chinese, Japanese,
// Arabic, Hindi, Russian, Ukrainian, Vietnamese).

export const COHERE_STT_VARIANT = "cohere-nano";
export const COHERE_STT_MODEL = "cohere-transcribe-2.0-nano";
export const COHERE_STT_ENDPOINT = "https://api.cohere.com/v2/audio/transcriptions";
/** Where the key is stored (a secret setting: encrypted, packages/db getSetting). */
export const COHERE_STT_KEY_SETTING = "cohere_api_key";
/** The app's curated languages Cohere transcribes. The curated set is a subset of
 *  Cohere's 14; the agent refuses any language not in this list rather than have
 *  Cohere read the wrong one. */
/** The same list, as the literal tuple the web narrows to LanguageCode. */
export const COHERE_STT_CURATED = ["en", "es", "fr", "de", "it", "pt", "hi", "zh", "ja", "ko", "uk", "ru"] as const;
/** Kept as plain strings so the agent can check a raw query string with includes();
 *  the web narrows it to LanguageCode where it builds the family. */
export const COHERE_STT_LANGS: readonly string[] = COHERE_STT_CURATED;
