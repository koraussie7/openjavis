// codec.cpp — ES8311 (speaker DAC) + ES7210 (mic ADC) bring-up over I2C.
//
// Register values are ported from Espressif's esp_codec_dev (esp-adf)
// es8311.c / es7210.c, for the common fixed case: 16 kHz, 16-bit, I2S/Normal,
// stereo slots, codec in SLAVE mode (ESP32 is the I2S master).
//
// MCLK = 4.096 MHz on GPIO2 (MCLK = 256 × 16 kHz), which is the mclk_div=256
// entry both codecs' coefficient tables use for 16 kHz.
#include "codec.h"
#include <Arduino.h>
#include <Wire.h>
#include "config.h"

#if CODE_ES8311
#define ES8311_ADDR 0x18
#endif
#if CODE_ES7210
#define ES7210_ADDR 0x40
#endif

#if CODE_ES8311 || CODE_ES7210
static bool s_micAdc = false;
static uint32_t s_i2cFail = 0;

static bool wr(int addr, uint8_t reg, uint8_t val)
{
  Wire.beginTransmission(addr);
  Wire.write(reg);
  Wire.write(val);
  uint8_t err = Wire.endTransmission();
  if (err != 0)
    s_i2cFail++;
  return err == 0;
}

static bool rd(int addr, uint8_t reg, uint8_t *val)
{
  Wire.beginTransmission(addr);
  Wire.write(reg);
  if (Wire.endTransmission(false) != 0)
    return false;
  if (Wire.requestFrom(addr, 1) != 1)
    return false;
  *val = Wire.read();
  return true;
}

// Read-modify-write: clear bits in `mask`, then OR in `set`.
static bool upd(int addr, uint8_t reg, uint8_t mask, uint8_t set)
{
  uint8_t v = 0;
  if (!rd(addr, reg, &v))
    return false;
  v = (uint8_t)((v & ~mask) | (set & mask));
  return wr(addr, reg, v);
}
#endif

// ---------------------------------------------------------------------------
// ES8311 — speaker DAC
// ---------------------------------------------------------------------------
#if CODE_ES8311
static bool es8311_open()
{
  const int A = ES8311_ADDR;
  uint8_t v;
  bool ok = true;
  if (!rd(A, 0x0D, &v) || v != 0xFA)
    ok &= wr(A, 0x0D, 0xFA);
  // I2C noise immunity (written twice on purpose, per the vendor driver)
  ok &= wr(A, 0x44, 0x08);
  ok &= wr(A, 0x44, 0x08);
  ok &= wr(A, 0x01, 0x30);
  ok &= wr(A, 0x02, 0x00);
  ok &= wr(A, 0x03, 0x10);
  ok &= wr(A, 0x16, 0x24); // mic PGA (unused path)
  ok &= wr(A, 0x04, 0x10);
  ok &= wr(A, 0x05, 0x00);
  ok &= wr(A, 0x0B, 0x00);
  ok &= wr(A, 0x0C, 0x00);
  ok &= wr(A, 0x10, 0x1F);
  ok &= wr(A, 0x11, 0x7F);
  ok &= wr(A, 0x00, 0x80);
  // Slave mode (bit6 = 0): ESP32 drives BCLK/LRCK.
  if (rd(A, 0x00, &v))
    ok &= wr(A, 0x00, (uint8_t)(v & 0xBF));
  // REG01: use external MCLK from the pad (bit7 = 0), keep clock enabled.
  ok &= wr(A, 0x01, 0x3F);
  // REG06: SCLK not inverted.
  if (rd(A, 0x06, &v))
    ok &= wr(A, 0x06, (uint8_t)(v & ~0x20));
  ok &= wr(A, 0x13, 0x10);
  ok &= wr(A, 0x1B, 0x0A);
  ok &= wr(A, 0x1C, 0x6A);
  ok &= wr(A, 0x44, 0x58); // internal reference ADCL + DACR
  return ok;
}

static bool es8311_config()
{
  const int A = ES8311_ADDR;
  bool ok = true;
  // 16-bit serial sample width (bits [4:3] of REG09/0A = 0b11).
  ok &= upd(A, 0x09, 0x1C, 0x0C);
  ok &= upd(A, 0x0A, 0x1C, 0x0C);
  // I2S/Normal format.
  ok &= upd(A, 0x09, 0x03, 0x00);
  ok &= upd(A, 0x0A, 0x03, 0x00);

  // --- Clock config for MCLK = 4.096 MHz, Fs = 16 kHz (slave) ---
  // REG02: pre_div = 1 (bits[7:5]=0), pre_multi = x1 (bits[4:3]=0), keep [2:0].
  ok &= upd(A, 0x02, 0xF8, 0x00);
  ok &= wr(A, 0x05, 0x00);        // adc_div = 1, dac_div = 1
  ok &= upd(A, 0x03, 0x7F, 0x10); // fs_mode = 0, adc_osr = 16
  ok &= upd(A, 0x04, 0x7F, 0x10); // dac_osr = 16
  ok &= upd(A, 0x07, 0x3F, 0x04); // lrck_h = 4
  ok &= wr(A, 0x08, 0x10);        // lrck_l = 16
  // REG06 bclk_div = 1 → bits[4:0] = 0. (16-bit stereo, BCLK = 512 kHz.)
  ok &= upd(A, 0x06, 0x1F, 0x00);
  return ok;
}

static bool es8311_start()
{
  const int A = ES8311_ADDR;
  uint8_t v;
  bool ok = true;
  ok &= upd(A, 0x00, 0x40, 0x00); // slave: clear master bit
  ok &= wr(A, 0x01, 0x3F);        // external MCLK, clocks on
  // Un-mute serial ports (clear bit6) on DAC (0x09) and ADC (0x0A).
  if (rd(A, 0x09, &v))
    ok &= wr(A, 0x09, (uint8_t)(v & ~0x40));
  if (rd(A, 0x0A, &v))
    ok &= wr(A, 0x0A, (uint8_t)(v & ~0x40));
  ok &= wr(A, 0x17, 0xBF); // ADC volume
  ok &= wr(A, 0x0E, 0x02);
  ok &= wr(A, 0x12, 0x00); // enable DAC
  ok &= wr(A, 0x14, 0x1A);
  // digital_mic = 0 (analog path via ADC0); ES8311's own ADC is unused.
  if (rd(A, 0x14, &v))
    ok &= wr(A, 0x14, (uint8_t)(v & ~0x40));
  ok &= wr(A, 0x0D, 0x01); // power up everything
  ok &= wr(A, 0x15, 0x40);
  ok &= wr(A, 0x37, 0x08);
  ok &= wr(A, 0x45, 0x00);
  ok &= wr(A, 0x32, 0xBF); // DAC volume ≈ 0 dB
  return ok;
}

static bool es8311_init()
{
  bool ok = es8311_open();
  ok = es8311_config() && ok;
  ok = es8311_start() && ok;
  return ok;
}
#endif

// ---------------------------------------------------------------------------
// ES7210 — microphone ADC (two analog mics → slots 0/1)
// ---------------------------------------------------------------------------
#if CODE_ES7210
static bool es7210_mic_select()
{
  const int A = ES7210_ADDR;
  bool ok = true;
  // Clear PGA mutes, power up MIC1/2 bias path.
  for (int i = 0; i < 4; i++)
    ok &= upd(A, (uint8_t)(0x43 + i), 0x10, 0x00);
  ok &= wr(A, 0x4B, 0xFF);
  ok &= wr(A, 0x4C, 0xFF);
  if (MIC_GAIN_DB < 0)
    return ok;

  // PGA gain 0..14 in 3 dB steps, bits[3:0] of REG43/44; bit4 = PGA enable.
  int g = MIC_GAIN_DB / 3;
  if (g > 14)
    g = 14;
  uint8_t gain = (uint8_t)(0x10 | (g & 0x0F));
  // MIC1 → slot 0
  ok &= upd(A, 0x01, 0x0B, 0x00); // enable MIC1 clock
  ok &= wr(A, 0x4B, 0x00);        // power MIC1/2 group
  ok &= wr(A, 0x43, gain);
  // MIC2 → slot 1
  ok &= wr(A, 0x44, gain);
  // (MIC3/4 left powered down.)
  // Two mics < TDM threshold → normal (non-TDM) I2S.
  ok &= wr(A, 0x12, 0x00);
  return ok;
}

static bool es7210_open()
{
  const int A = ES7210_ADDR;
  bool ok = true;
  ok &= wr(A, 0x00, 0xFF);
  ok &= wr(A, 0x00, 0x41);
  ok &= wr(A, 0x01, 0x3F);
  ok &= wr(A, 0x09, 0x30);
  ok &= wr(A, 0x0A, 0x30);
  ok &= wr(A, 0x23, 0x2A);
  ok &= wr(A, 0x22, 0x0A);
  ok &= wr(A, 0x20, 0x0A);
  ok &= wr(A, 0x21, 0x2A);
  // Slave mode (bit0 = 0): ESP32 drives clocks.
  ok &= upd(A, 0x08, 0x01, 0x00);
  ok &= wr(A, 0x40, 0x43);
  ok &= wr(A, 0x41, 0x70); // MIC bias 2.87 V
  ok &= wr(A, 0x42, 0x70);
  ok &= wr(A, 0x07, 0x20); // OSR (master-only; harmless)
  ok &= wr(A, 0x02, 0xC1);
  ok &= es7210_mic_select();
  // Resample-free path: 16-bit samples, I2S/Normal.
  ok &= upd(A, 0x11, 0xFC, 0x00);
  return ok;
}

static bool es7210_start()
{
  const int A = ES7210_ADDR;
  uint8_t off = 0x3F;
  rd(A, 0x01, &off); // capture the clock-off value
  bool ok = true;
  ok &= wr(A, 0x01, off);
  ok &= wr(A, 0x06, 0x00);
  ok &= wr(A, 0x40, 0x43);
  ok &= wr(A, 0x47, 0x08);
  ok &= wr(A, 0x48, 0x08);
  ok &= wr(A, 0x49, 0x08);
  ok &= wr(A, 0x4A, 0x08);
  ok &= wr(A, 0x40, 0x43);
  ok &= wr(A, 0x00, 0x71);
  ok &= wr(A, 0x00, 0x41);
  ok &= wr(A, 0x47, 0xFF);
  ok &= wr(A, 0x48, 0xFF);
  ok &= wr(A, 0x49, 0xFF);
  ok &= wr(A, 0x4A, 0xFF);
  ok &= wr(A, 0x4B, 0xFF);
  ok &= wr(A, 0x4C, 0xFF);
  ok &= wr(A, 0x40, 0xC0);
  ok &= wr(A, 0x01, 0x7F);
  ok &= wr(A, 0x06, 0x07);
  // Re-apply mic selection so MIC1/2 stay enabled after the start sequence.
  ok &= es7210_mic_select();
  return ok;
}

static bool es7210_init()
{
  bool ok = es7210_open();
  ok = es7210_start() && ok;
  return ok;
}
#endif

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------
bool codecInit()
{
#if !CODE_ES8311 && !CODE_ES7210
  // PCM5101 + MEMS mic path: no I2C codec to bring up.
  Serial.println("[codec] none needed (PCM5101 + digital MEMS mic)");
  return true;
#else
  Wire.begin(I2C_SDA, I2C_SCL);
  Wire.setClock(400000);
#endif

#if CODE_ES8311
  bool ok = es8311_init();
  Serial.printf("[codec] ES8311 %s\n", ok ? "ok" : "FAILED");
#else
  bool ok = true;
#endif

#if CODE_ES7210
  bool micOk = es7210_init();
  s_micAdc = micOk;
  Serial.printf("[codec] ES7210 %s\n", micOk ? "ok" : "FAILED");
  ok = ok && micOk;
#endif

#if SPK_PA_PIN >= 0
  pinMode(SPK_PA_PIN, OUTPUT);
  digitalWrite(SPK_PA_PIN, LOW); // amp idle until the first audio frame
#endif
  return ok;
}

void codecSetAmp(bool on)
{
#if SPK_PA_PIN >= 0
  digitalWrite(SPK_PA_PIN, on ? HIGH : LOW);
#else
  (void)on;
#endif
}

bool codecHasMicAdc()
{
#if CODE_ES7210
  return s_micAdc;
#else
  return false;
#endif
}
