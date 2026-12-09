// wav.cpp — minimal RIFF/WAVE parser + mono int16 conversion.
#include "wav.h"
#include <string.h>
#include <stdlib.h>

static uint16_t rd16(const uint8_t *p) { return (uint16_t)(p[0] | (p[1] << 8)); }
static uint32_t rd32(const uint8_t *p)
{
  return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) |
         ((uint32_t)p[3] << 24);
}

bool wavParse(const uint8_t *data, size_t len, WavInfo *out)
{
  if (!data || len < 12)
    return false;
  if (memcmp(data, "RIFF", 4) != 0 || memcmp(data + 8, "WAVE", 4) != 0)
    return false;

  bool haveFmt = false, haveData = false;
  uint16_t channels = 0, bits = 0, fmtTag = 0;
  uint32_t rate = 0;
  const uint8_t *pcm = nullptr;
  size_t pcmBytes = 0;

  size_t pos = 12;
  while (pos + 8 <= len)
  {
    const uint8_t *id = data + pos;
    uint32_t sz = rd32(data + pos + 4);
    size_t body = pos + 8;
    size_t avail = (body <= len) ? (len - body) : 0;
    if (sz > avail)
      sz = (uint32_t)avail; // tolerate truncated final chunk

    // A fmt chunk smaller than 16 bytes cannot describe PCM; skip it rather than read
    // past its body into whatever chunk comes next.
    if (memcmp(id, "fmt ", 4) == 0 && sz >= 16)
    {
      fmtTag = rd16(data + body);
      channels = rd16(data + body + 2);
      rate = rd32(data + body + 4);
      bits = rd16(data + body + 14);
      haveFmt = true;
    }
    else if (memcmp(id, "data", 4) == 0)
    {
      pcm = data + body;
      pcmBytes = sz;
      haveData = true;
    }
    // Chunks are word-aligned.
    pos = body + sz + (sz & 1);
  }

  if (!pcm)
    return false;
  if (!haveFmt || !haveData || channels == 0 || bits == 0)
    return false;
  if (fmtTag != 1 && fmtTag != 3)
    return false;
  if (!(bits == 8 || bits == 16 || bits == 24 || bits == 32))
    return false;
  // A PCM tone with no sample rate would resample with a zero ratio (0 / 0 = NaN).
  if (rate == 0)
    return false;

  out->pcm = pcm;
  out->bytes = pcmBytes;
  out->channels = channels;
  out->bitsPerSample = bits;
  out->formatTag = fmtTag;
  out->sampleRate = rate;
  return true;
}

static int32_t sampleAt(const WavInfo &wav, size_t frame, uint16_t ch)
{
  // Clamp: `bytes` is the data chunk length, which a malformed (or truncated)
  // stream can leave short of the last frame, so trust the buffer, not floor().
  size_t off = (frame * wav.channels + ch) * (wav.bitsPerSample / 8);
  if (off + (wav.bitsPerSample / 8) > wav.bytes)
    return 0;
  const uint8_t *p = wav.pcm + off;
  if (wav.formatTag == 3 && wav.bitsPerSample == 32)
  {
    float f;
    memcpy(&f, p, 4);
    int32_t v = (int32_t)(f * 2147483647.0f);
    return v >> 16; // to int16 range
  }
  switch (wav.bitsPerSample)
  {
  case 8:
    return ((int32_t)p[0] - 128) << 8; // unsigned 8-bit
  case 16:
    return (int16_t)rd16(p);
  case 24:
  { // little-endian 24-bit
    int32_t v = (int32_t)((uint32_t)p[0] << 8 | (uint32_t)p[1] << 16 |
                          (uint32_t)p[2] << 24);
    return v >> 16;
  }
  case 32:
    return (int32_t)rd32(p) >> 16;
  default:
    return 0;
  }
}

int16_t *wavToMonoS16(const WavInfo &wav, size_t *outLen)
{
  *outLen = 0;
  if (!wav.pcm || wav.channels == 0)
    return nullptr;
  size_t frameBytes = (size_t)wav.channels * (wav.bitsPerSample / 8);
  if (frameBytes == 0)
    return nullptr;
  size_t frames = wav.bytes / frameBytes;
  if (frames == 0)
    return nullptr;

  int16_t *out = (int16_t *)malloc(frames * sizeof(int16_t));
  if (!out)
    return nullptr;
  for (size_t i = 0; i < frames; i++)
  {
    int32_t acc = 0;
    for (uint16_t c = 0; c < wav.channels; c++)
      acc += sampleAt(wav, i, c);
    out[i] = (int16_t)(acc / wav.channels);
  }
  *outLen = frames;
  return out;
}
