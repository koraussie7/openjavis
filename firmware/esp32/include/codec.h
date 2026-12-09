// codec.h — onboard audio codec bring-up for the Waveshare ESP32-S3-Touch-LCD-1.85C.
//
// The V2 board does not connect the I2S bus straight to a speaker/mic: the bus
// goes to an ES8311 DAC (speaker, via an NS4150B amp gated on GPIO15) and an
// ES7210 ADC (two analog mics). Both codecs must be configured over the shared
// I2C bus before any audio flows. This module does that with the same register
// sequences ESP-ADF's esp_codec_dev uses, trimmed to a fixed 16 kHz / 16-bit /
// stereo-slot slave setup to match the server's wire format.
//
// The V1 board (PCM5101 DAC + digital MEMS mic) needs none of this and is
// skipped via the CODE_ES8311 / CODE_ES7210 flags in config.h.
#pragma once
#include <stdbool.h>

// Initialises the shared I2C bus and, when required, the ES8311 and ES7210.
// On the V2 board it also releases the amp (SPK_PA_PIN) low until playback.
// Returns true if every codec required by the board answered.
bool codecInit();

// Enable/disable the speaker power amplifier (V2 only; no-op elsewhere).
void codecSetAmp(bool on);

// True if the ES7210 mic ADC was initialised on this board/run.
bool codecHasMicAdc();
