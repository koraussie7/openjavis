// wav.h — minimal RIFF/WAVE parser for the base64 `audio` payloads the server
// sends in `line` and `listen` frames.
//
// Handles PCM (format 1) and IEEE float (format 3), any channel count, any
// sample rate. The server's simulated tones and OpenVoice/ElevenLabs output are
// all plain 16-bit PCM WAV, so this is deliberately small — no IMA/ADPCM.
#pragma once
#include <stddef.h>
#include <stdint.h>

struct WavInfo {
  const uint8_t *pcm;   // points into the caller's buffer (do not free)
  size_t         bytes; // PCM data length
  uint16_t       channels;
  uint16_t       bitsPerSample;
  uint16_t       formatTag; // 1 = PCM, 3 = IEEE float
  uint32_t       sampleRate;
};

// Parses a complete WAV file in memory. Returns true on success.
// On failure `out` is left untouched.
bool wavParse(const uint8_t *data, size_t len, WavInfo *out);

// Converts WAV PCM data to a freshly malloc'd int16 mono buffer at the WAV's own
// sample rate (no resample — audioPlayPcm16() does that). Returns nullptr on
// failure; sets *outLen to the sample count.
int16_t *wavToMonoS16(const WavInfo &wav, size_t *outLen);
