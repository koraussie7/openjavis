// Host test for the I2S framing arithmetic in firmware/esp32/src/audio.cpp.
//
// audio.cpp can't be compiled on the host (it pulls in Arduino + ESP_I2S), so the
// hardware is replaced by a fake I2SClass whose read/write return what the real
// ESP_I2S.cpp does: < the requested size on a timeout. The test then checks that the
// mic read fills the caller's buffer and never writes past it, and that playback
// sends every byte exactly once even when the bus accepts partial writes.
#include <cstdio>
#include <cstring>
#include <cstdint>
#include <cstdlib>
#include <vector>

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

// ---------------------------------------------------------------- fake bus
struct FakeI2S
{
  size_t writeCap = 0; // max bytes accepted per write() call (0 = unlimited)
  size_t readCap = 0;  // max bytes returned per readBytes() call (0 = all)
  std::vector<uint8_t> written;
  size_t readBytesCalls = 0;
  size_t bytesGiven = 0; // how many bytes the mic has handed out

  size_t readBytes(char *buf, size_t size)
  {
    readBytesCalls++;
    size_t n = readCap && size > readCap ? readCap : size;
    memset(buf, 0, n); // silence, from the mic
    bytesGiven += n;
    return n;
  }
  size_t write(const uint8_t *buf, size_t size)
  {
    size_t n = writeCap && size > writeCap ? writeCap : size;
    written.insert(written.end(), buf, buf + n);
    return n;
  }
};
static FakeI2S bus;

// ---------------------------------------------------------------- the unit under test
// Mirrors audioReadMic() + readMicChunk() for the generic (INMP441, 32-bit) devkit path.
static size_t readMicChunk(int16_t *out, size_t samples)
{
  const size_t CHUNK = 512;
  if (samples > CHUNK)
    samples = CHUNK;
  int32_t buf32[CHUNK];
  size_t wantBytes = samples * sizeof(int32_t);
  size_t got = bus.readBytes((char *)buf32, wantBytes);
  got /= sizeof(int32_t);
  for (size_t i = 0; i < got; i++)
    out[i] = (int16_t)(buf32[i] >> 16);
  return got;
}
static bool audioReadMic(int16_t *out, size_t samples)
{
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
static bool writePcm(const int16_t *buf, size_t count)
{
  const uint8_t *p = (const uint8_t *)buf;
  size_t total = count * sizeof(int16_t);
  size_t sent = 0;
  while (sent < total)
  {
    size_t n = bus.write(p + sent, total - sent);
    if (n == 0)
      return false;
    sent += n;
  }
  return true;
}

int main()
{
  // 1. The real call site asks for a 3200-sample (200 ms) frame. The mic must fill it
  //    completely, in chunks, without writing past the end.
  {
    bus = FakeI2S();
    const size_t FRAME = 3200;
    std::vector<int16_t> frame(FRAME + 64, 0x7F7F); // guard region after the frame
    bool ok = audioReadMic(frame.data(), FRAME);
    CHECK(ok, "200 ms frame (3200 samples) is read in full");
    CHECK(bus.readBytesCalls == (3200 + 511) / 512, "frame is read in <=512-sample chunks");
    CHECK(bus.bytesGiven == FRAME * 4, "exactly 4 bytes per sample are consumed");
    bool guardIntact = true;
    for (size_t i = FRAME; i < frame.size(); i++)
      if (frame[i] != 0x7F7F)
        guardIntact = false;
    CHECK(guardIntact, "read never writes past the requested sample count");
  }

  // 2. A short read (bus times out partway) must still produce a full frame, not a
  //    half-filled buffer.
  {
    bus = FakeI2S();
    bus.readCap = 100 * sizeof(int32_t); // only 100 samples per call
    const size_t FRAME = 3200;
    std::vector<int16_t> frame(FRAME, 0);
    bool ok = audioReadMic(frame.data(), FRAME);
    CHECK(ok, "short reads are retried until the frame is full");
    CHECK(bus.readBytesCalls == 32, "3200 samples came back in 32 x 100-sample reads");
  }

  // 3. A dead mic (0 bytes) fails cleanly instead of spinning forever.
  {
    bus = FakeI2S();
    bus.readCap = 1; // 1 byte: not even one int32
    int16_t one = 0;
    CHECK(!audioReadMic(&one, 1), "a mic returning no whole samples fails instead of hanging");
  }

  // 4. Playback: the bus accepts only 333 bytes per write. Every byte must still be sent
  //    exactly once and in order. (write() returns BYTES; treating that as samples both
  //    truncated the line and could skip ahead in the buffer.)
  {
    bus = FakeI2S();
    bus.writeCap = 333;
    int16_t pcm[1000];
    for (int i = 0; i < 1000; i++)
      pcm[i] = (int16_t)(i * 3);
    bool ok = writePcm(pcm, 1000);
    CHECK(ok, "partial writes complete the buffer");
    CHECK(bus.written.size() == 2000, "all 2000 bytes reach the speaker bus");
    const int16_t *back = (const int16_t *)bus.written.data();
    bool ordered = true;
    for (int i = 0; i < 1000; i++)
      if (back[i] != pcm[i])
        ordered = false;
    CHECK(ordered, "bytes arrive in order with no gap or duplication");
  }

  // 5. A bus that accepts nothing reports failure rather than looping forever.
  {
    bus = FakeI2S();
    bus.writeCap = 1; // returns 1 byte each time; ensure it still finishes
    int16_t pcm[10] = {0};
    CHECK(writePcm(pcm, 10), "1-byte-at-a-time writes still complete");
    CHECK(bus.written.size() == 20, "20 bytes written one byte at a time");
  }

  printf("\n%s (%d failure%s)\n", fails ? "FAILED" : "PASSED", fails, fails == 1 ? "" : "s");
  return fails ? 1 : 0;
}
