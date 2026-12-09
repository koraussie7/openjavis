// audio.cpp — I2S microphone capture and speaker playback.
//
// Uses the Arduino ESP32 core 4.x I2SClass (ESP_I2S.h).
//
// Waveshare ESP32-S3-Touch-LCD-1.85C: one duplex I2S bus (MCLK/BCLK/WS shared by
// the ES8311 DAC and ES7210 ADC) in 16-bit stereo slots. The ES7210 puts the two
// mics on the left/right slots, so we average them down to mono. The codecs
// themselves are configured in codec.cpp.
//
// Generic devkit: separate RX/TX buses. A 32-bit mono mic (INMP441) is shifted
// right by 16 into int16; a MONO speaker works a sample at a time.
#include "audio.h"
#include <Arduino.h>
#include <ESP_I2S.h>
#include "config.h"
#include "codec.h"

static bool g_ready = false;
static I2SClass micI2S;
static I2SClass spkI2S;

#if BOARD_WAVESHARE_1_85C
// One duplex bus shared by DAC and ADC (1.85C).
#define SINGLE_I2S_BUS 1
#else
// Two separate buses (Touch-LCD-1.85 non-C, or generic devkit).
#define SINGLE_I2S_BUS 0
#endif

#if SINGLE_I2S_BUS
// One bus: RX (mic) and TX (speaker) live on the same peripheral.
static bool initBus()
{
  if (!micI2S.setPort(I2S_NUM_0))
    return false;
#if WS_1_85C_REVISION >= 2
  micI2S.setPins(I2S_BCLK, I2S_WS, I2S_DOUT, I2S_DIN, I2S_MCLK);
#else
  // V1 has no MCLK line to the PCM5101/MEMS path.
  micI2S.setPins(I2S_BCLK, I2S_WS, I2S_DOUT, I2S_DIN, -1);
#endif
  if (!micI2S.begin(I2S_MODE_STD, MIC_SAMPLE_RATE, I2S_DATA_BIT_WIDTH_16BIT,
                    I2S_SLOT_MODE_STEREO))
  {
    return false;
  }
  return true;
}
#else
static bool initBus()
{
  if (!micI2S.setPort(I2S_NUM_0))
    return false;
  micI2S.setPins(I2S_MIC_BCLK, I2S_MIC_WS, -1, I2S_MIC_DIN);
#if MIC_32BIT_STEREO
  // Waveshare 1.85 MEMS mic: 32-bit STEREO slots (mono stalls); audio on R slot.
  if (!micI2S.begin(I2S_MODE_STD, MIC_SAMPLE_RATE, I2S_DATA_BIT_WIDTH_32BIT,
                    I2S_SLOT_MODE_STEREO))
    return false;
#elif MIC_32BIT_SLOT
  // INMP441: 24-bit in 32-bit mono-left slots.
  if (!micI2S.begin(I2S_MODE_STD, MIC_SAMPLE_RATE, I2S_DATA_BIT_WIDTH_32BIT,
                    I2S_SLOT_MODE_MONO, I2S_STD_SLOT_LEFT))
    return false;
#else
  if (!micI2S.begin(I2S_MODE_STD, MIC_SAMPLE_RATE, I2S_DATA_BIT_WIDTH_16BIT,
                    I2S_SLOT_MODE_MONO, I2S_STD_SLOT_LEFT))
    return false;
#endif
  if (!spkI2S.setPort(I2S_NUM_1))
    return false;
  spkI2S.setPins(I2S_SPK_BCLK, I2S_SPK_LRC, I2S_SPK_DOUT, -1);
  if (!spkI2S.begin(I2S_MODE_STD, MIC_SAMPLE_RATE, I2S_DATA_BIT_WIDTH_16BIT,
                    I2S_SLOT_MODE_MONO, I2S_STD_SLOT_LEFT))
  {
    return false;
  }
  return true;
}
#endif

bool audioInit()
{
  if (g_ready)
    return true;
  // Bring up the codec(s) first: the ES8311 needs to be configured before the
  // first frame, and it also owns the amp enable.
  codecInit();
  if (!initBus())
  {
    Serial.println("[audio] I2S init failed");
    return false;
  }
  g_ready = true;
  return true;
}

bool audioReady() { return g_ready; }

// Read one chunk of the mic, into a buffer that is never bigger than what was asked for.
//
// readBytes() only promises to fill `size` bytes, so the caller may bound it with whatever
// it has room to hold. Reading into a fixed maximum-size stack buffer and trusting the read
// to be short is how a large request overruns the stack.
static size_t readMicChunk(int16_t *out, size_t samples)
{
#if SINGLE_I2S_BUS
  // Stereo 16-bit slots → read 2 samples per mono frame and average L/R.
  const size_t CHUNK = 256;
  if (samples > CHUNK)
    samples = CHUNK;
  int16_t st[CHUNK * 2];
  size_t wantBytes = samples * 2 * sizeof(int16_t);
  size_t got = micI2S.readBytes((char *)st, wantBytes);
  got /= (2 * sizeof(int16_t));
  for (size_t i = 0; i < got; i++)
  {
    int32_t sum = (int32_t)st[2 * i] + (int32_t)st[2 * i + 1];
    out[i] = (int16_t)(sum / 2);
  }
  return got;
#elif MIC_32BIT_STEREO
  // 32-bit stereo words; the MEMS sample sits in the RIGHT slot (the left word
  // is a 0/1 status flag). Take >>12 of the right word: 24-bit data → int16
  // with ~4x extra gain, since this mic's output is small (−40 dBFS-ish).
  const size_t CHUNK = 256; // mono frames per call
  if (samples > CHUNK)
    samples = CHUNK;
  int32_t buf32[CHUNK * 2];
  size_t got = micI2S.readBytes((char *)buf32, samples * 2 * sizeof(int32_t));
  got /= (2 * sizeof(int32_t));
  for (size_t i = 0; i < got; i++)
  {
    int32_t v = buf32[2 * i + 1] >> 12; // right slot, 24-bit in high bits
    if (v > 32767)
      v = 32767;
    if (v < -32768)
      v = -32768;
    out[i] = (int16_t)v;
  }
  return got;
#elif MIC_32BIT_SLOT
  // 24-bit mic in 32-bit left slots → shift down to int16.
  const size_t CHUNK = 512;
  if (samples > CHUNK)
    samples = CHUNK;
  int32_t buf32[CHUNK];
  size_t wantBytes = samples * sizeof(int32_t);
  size_t got = micI2S.readBytes((char *)buf32, wantBytes);
  got /= sizeof(int32_t);
  for (size_t i = 0; i < got; i++)
    out[i] = (int16_t)(buf32[i] >> 16);
  return got;
#else
  const size_t CHUNK = 512;
  if (samples > CHUNK)
    samples = CHUNK;
  int32_t buf32[CHUNK];
  size_t wantBytes = samples * sizeof(int32_t);
  size_t got = micI2S.readBytes((char *)buf32, wantBytes);
  got /= sizeof(int32_t);
  for (size_t i = 0; i < got; i++)
    out[i] = (int16_t)(buf32[i] >> 16);
  return got;
#endif
}

bool audioReadMic(int16_t *out, size_t samples)
{
  if (!g_ready)
    return false;
  size_t done = 0;
  while (done < samples)
  {
    size_t got = readMicChunk(out + done, samples - done);
    if (got == 0)
      return false;
    done += got;
  }
  return true;
}

// Linear resample a mono int16 buffer from srcRate to MIC_SAMPLE_RATE.
// Returns a malloc'd buffer (free it when done) and its sample count, or nullptr.
// A zero source rate or length is rejected: ratio would otherwise divide by zero.
static int16_t *resampleMono(const int16_t *in, size_t inLen, uint32_t srcRate,
                             size_t *outLen)
{
  *outLen = 0;
  if (!in || inLen == 0 || srcRate == 0)
    return nullptr;
  if (srcRate == MIC_SAMPLE_RATE)
  {
    int16_t *copy = (int16_t *)malloc(inLen * sizeof(int16_t));
    if (!copy)
      return nullptr;
    memcpy(copy, in, inLen * sizeof(int16_t));
    *outLen = inLen;
    return copy;
  }
  double ratio = (double)srcRate / (double)MIC_SAMPLE_RATE;
  size_t n = (size_t)((double)inLen / ratio);
  if (n == 0)
    return nullptr;
  int16_t *out = (int16_t *)malloc(n * sizeof(int16_t));
  if (!out)
    return nullptr;
  for (size_t i = 0; i < n; i++)
  {
    double src = i * ratio;
    size_t i0 = (size_t)src;
    size_t i1 = (i0 + 1 < inLen) ? i0 + 1 : i0;
    double frac = src - i0;
    out[i] = (int16_t)((1.0 - frac) * in[i0] + frac * in[i1]);
  }
  *outLen = n;
  return out;
}

// Blocking write of an interleaved int16 buffer to the speaker bus.
// I2SClass::write() returns BYTES written, not samples, and may write only part of the
// buffer, so this loops until the whole buffer is out rather than comparing the two.
static bool writePcm(const int16_t *buf, size_t count)
{
  const uint8_t *p = (const uint8_t *)buf;
  size_t total = count * sizeof(int16_t);
  size_t sent = 0;
  while (sent < total)
  {
#if SINGLE_I2S_BUS
    size_t n = micI2S.write(p + sent, total - sent);
#else
    size_t n = spkI2S.write(p + sent, total - sent);
#endif
    if (n == 0)
      return false;
    sent += n;
  }
  return true;
}

bool audioPlayPcm16(const uint8_t *pcm, size_t bytes, uint16_t channels,
                    uint32_t sampleRate)
{
  if (!g_ready)
    return false;
  if (!pcm || channels == 0)
    return false; // channels == 0 would divide by zero below
  size_t frames = bytes / (2 * channels);
  if (frames == 0)
    return true;

  // Down-mix to mono int16.
  int16_t *mono = (int16_t *)malloc(frames * sizeof(int16_t));
  if (!mono)
    return false;
  const int16_t *s = (const int16_t *)(const void *)pcm;
  if (channels == 1)
  {
    memcpy(mono, s, frames * 2);
  }
  else
  {
    for (size_t i = 0; i < frames; i++)
    {
      int32_t acc = 0;
      for (uint16_t c = 0; c < channels; c++)
        acc += s[i * channels + c];
      mono[i] = (int16_t)(acc / channels);
    }
  }

  size_t outLen = 0;
  int16_t *out = resampleMono(mono, frames, sampleRate, &outLen);
  free(mono);
  if (!out || outLen == 0)
  {
    free(out);
    return false;
  }

  codecSetAmp(true);
  bool ok = true;
#if SINGLE_I2S_BUS
  // Duplicate each mono sample into L/R. Write in chunks so a long line does
  // not need a second full-size buffer.
  const size_t CHUNK = 480;
  int16_t st[CHUNK * 2];
  size_t done = 0;
  while (done < outLen)
  {
    size_t n = outLen - done;
    if (n > CHUNK)
      n = CHUNK;
    for (size_t i = 0; i < n; i++)
    {
      st[2 * i] = out[done + i];
      st[2 * i + 1] = out[done + i];
    }
    if (!writePcm(st, n * 2))
    {
      ok = false;
      break;
    }
    done += n;
  }
#else
  ok = writePcm(out, outLen);
#endif
  free(out);
  codecSetAmp(false);
  return ok;
}
