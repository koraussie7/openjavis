// Host test for firmware/esp32/src/wav.cpp.
//
// The parser reads a length field out of the file, so a hostile or truncated header is
// the interesting case: the fix must reject it, never read past `len`.
#include "../../src/wav.cpp"
#include <cstdio>
#include <vector>
#include <cstring>
#include <cstdint>

static int fails = 0;
#define CHECK(cond, msg)         \
  do                             \
  {                              \
    if (!(cond))                 \
    {                            \
      printf("FAIL: %s\n", msg); \
      fails++;                   \
    }                            \
    else                         \
      printf("ok  : %s\n", msg); \
  } while (0)

typedef std::vector<uint8_t> Bytes;

static void put16(Bytes &b, uint16_t v)
{
  b.push_back(v & 0xFF);
  b.push_back(v >> 8);
}
static void put32(Bytes &b, uint32_t v)
{
  for (int i = 0; i < 4; i++)
    b.push_back((v >> (8 * i)) & 0xFF);
}
static void putStr(Bytes &b, const char *s)
{
  while (*s)
    b.push_back((uint8_t)*s++);
}

// A well-formed mono 16-bit WAV of `frames` samples at `rate`.
static Bytes makeWav(uint16_t channels, uint32_t rate, uint16_t bits, size_t frames)
{
  Bytes b;
  size_t dataBytes = frames * channels * (bits / 8);
  putStr(b, "RIFF");
  put32(b, (uint32_t)(36 + dataBytes));
  putStr(b, "WAVE");
  putStr(b, "fmt ");
  put32(b, 16);
  put16(b, 1);
  put16(b, channels);
  put32(b, rate);
  put32(b, rate * channels * bits / 8);
  put16(b, channels * bits / 8);
  put16(b, bits);
  putStr(b, "data");
  put32(b, (uint32_t)dataBytes);
  for (size_t i = 0; i < dataBytes; i++)
    b.push_back((uint8_t)(i * 7));
  return b;
}

int main()
{
  // 1. A normal OpenVoice-shaped WAV (mono, 22050 Hz) parses and converts.
  {
    Bytes w = makeWav(1, 22050, 16, 100);
    WavInfo info;
    CHECK(wavParse(w.data(), w.size(), &info), "valid mono 22.05k WAV parses");
    CHECK(info.channels == 1 && info.sampleRate == 22050 && info.bitsPerSample == 16, "header fields read");
    size_t n = 0;
    int16_t *m = wavToMonoS16(info, &n);
    CHECK(m && n == 100, "wavToMonoS16 returns every frame");
    free(m);
  }

  // 2. A fmt chunk that claims 16 bytes but has nowhere to come from (header only).
  //    The fmt field reads are guarded by `sz >= 16`, and `sz` is clamped to the bytes
  //    left in the buffer, so this is rejected without reading past the end.
  {
    Bytes hw;
    putStr(hw, "RIFF");
    put32(hw, 100);
    putStr(hw, "WAVE");
    putStr(hw, "fmt ");
    put32(hw, 16); // length field only, no fmt body
    putStr(hw, "data");
    put32(hw, 0);
    WavInfo info;
    bool ok = wavParse(hw.data(), hw.size(), &info);
    CHECK(!ok, "truncated fmt chunk is rejected, not read past the end");
  }

  // 3. A data chunk longer than the file is clamped to what is actually there, and the
  //    converter must not read past that clamp.
  {
    Bytes w = makeWav(1, 44100, 16, 10);
    WavInfo info;
    // Find the data chunk and lie about its size.
    for (size_t i = 0; i + 8 <= w.size(); i++)
    {
      if (memcmp(&w[i], "data", 4) == 0)
      {
        uint32_t big = 0x7FFFFFFF;
        memcpy(&w[i + 4], &big, 4);
        break;
      }
    }
    bool ok = wavParse(w.data(), w.size(), &info);
    CHECK(ok, "over-long data length still parses (clamped)");
    CHECK(info.bytes <= w.size(), "clamped data length never exceeds the buffer");
    size_t n = 0;
    int16_t *m = wavToMonoS16(info, &n);
    CHECK(m != nullptr && n == 10, "conversion stays inside the clamped chunk");
    free(m);
  }

  // 4. rate == 0 must be rejected (0/0 would become NaN in the resampler).
  {
    Bytes w = makeWav(1, 44100, 16, 10);
    for (size_t i = 0; i + 4 <= w.size(); i++)
      if (memcmp(&w[i], "fmt ", 4) == 0)
      {
        uint32_t z = 0;
        memcpy(&w[i + 12], &z, 4);
        break;
      } // rate field
    WavInfo info;
    CHECK(!wavParse(w.data(), w.size(), &info), "sample rate 0 is rejected");
  }

  // 5. wavToMonoS16 must trust `bytes`, not floor(): a chunk length that overstates the
  //    buffer must not read past it. The array is padded with a poison sample so an
  //    over-read lands on a value no real frame can produce.
  {
    const size_t realFrames = 4;
    int16_t real[realFrames + 1] = {100, -200, 300, -400, 0x7A5C};
    WavInfo info;
    info.pcm = (const uint8_t *)real;
    info.bytes = realFrames * 2 + 1; // one byte more than `realFrames` frames
    info.channels = 1;
    info.bitsPerSample = 16;
    info.formatTag = 1;
    info.sampleRate = 16000;
    size_t n = 0;
    int16_t *m = wavToMonoS16(info, &n);
    CHECK(n == realFrames, "no extra frame is produced from an overstated length");
    CHECK(m && !(n > realFrames && m[realFrames] == 0x7A5C), "no over-read into the poisoned sample");
    CHECK(m && m[3] == -400, "samples inside the real buffer are preserved");
    free(m);
  }

  // 6. Junk/truncated input never crashes.
  {
    WavInfo info;
    CHECK(!wavParse(nullptr, 0, &info), "null input rejected");
    Bytes junk = {'R', 'I', 'F', 'F', 0, 0, 0, 0, 'W', 'A', 'V', 'E'};
    CHECK(!wavParse(junk.data(), junk.size(), &info), "header-only file rejected");
    Bytes tiny = {'R', 'I'};
    CHECK(!wavParse(tiny.data(), tiny.size(), &info), "too-short buffer rejected");
  }

  printf("\n%s (%d failure%s)\n", fails ? "FAILED" : "PASSED", fails, fails == 1 ? "" : "s");
  return fails ? 1 : 0;
}
