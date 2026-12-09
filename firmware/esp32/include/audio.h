// audio.h — I2S microphone capture and speaker playback for the Lyra client.
#pragma once
#include <stddef.h>
#include <stdint.h>

bool audioInit();

// Reads exactly `samples` int16 mono samples at MIC_SAMPLE_RATE from the mic,
// blocking until the buffer is full. Returns false on I2S read error.
// `samples` should be MIC_SAMPLE_RATE * MIC_FRAME_MS / 1000 (3200 = 200 ms).
bool audioReadMic(int16_t *out, size_t samples);

// Plays a decoded 16-bit PCM mono/stereo buffer (from a WAV) at `sampleRate`,
// converting to mono + the speaker's 16 kHz if needed. Blocks until done.
// Returns false on buffer error or if playback was aborted.
bool audioPlayPcm16(const uint8_t *pcm, size_t bytes, uint16_t channels, uint32_t sampleRate);

// True once audioInit() succeeded.
bool audioReady();
