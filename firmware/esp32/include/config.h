// config.h — everything you need to edit before flashing.
//
// Defaults target the Waveshare ESP32-S3-Touch-LCD-1.85C (V2). This file is the
// ONLY place you should need to touch for a normal setup.
#pragma once

// ---------------------------------------------------------------------------
// Board / audio model
// ---------------------------------------------------------------------------
// BOARD number selects the onboard audio wiring:
//   1 = Waveshare ESP32-S3-Touch-LCD-1.85C. Audio goes through I2C codecs.
//         V2/2.1: ES8311 DAC + ES7210 mic ADC (I2C init required).
//         V1:     PCM5101 + MEMS mic (see WS_1_85C_REVISION).
//   2 = Waveshare ESP32-S3-Touch-LCD-1.85 (non-C, incl. rev 2.1). PCM5101 DAC
//         over a direct I2S bus (BCLK 48, LRC 38, DIN 47) and a digital MEMS
//         mic on a separate bus (BCLK 15, WS 2, DIN 39). NO I2C codec.
//   0 = generic ESP32-S3 devkit wired to an INMP441 + MAX98357A.
//
// If the serial log prints "[codec] ES8311 FAILED", the board has no I2C audio
// codec -> it is not a 1.85C V2; use BOARD 2 (Touch-LCD-1.85) or 0.
#define BOARD_WAVESHARE_1_85C 0
#define BOARD_WAVESHARE_1_85 2 // Touch-LCD-1.85 (PCM5101 + MEMS mic, no codec)

// Hardware revision:
//   2 = ES8311 speaker codec + ES7210 mic ADC over I2C (Touch-LCD-1.85C only).
//   1 = PCM5101 speaker DAC + digital MEMS mic, NO I2C codecs. This is the
//       audio path on the non-touch ESP32-S3-LCD-1.85 and on the discontinued
//       Touch-LCD-1.85C V1. Pinout: BCLK 15, WS 2, DOUT 47, DIN 39, no MCLK.
// If the serial log shows "[codec] ES8311 FAILED", your board has no I2C
// audio codec -> set this to 1.
#define WS_1_85C_REVISION 1

// ---------------------------------------------------------------------------
// WiFi
// ---------------------------------------------------------------------------
// Credentials are NOT compiled in. On first boot the board prompts for SSID +
// password over USB serial and saves them to NVS. Later boots reuse them; type
// "setup" at the serial prompt to change them. (These defines are unused.)
// #define WIFI_SSID ""
// #define WIFI_PASSWORD ""

// Optional static IP (leave all three empty strings to use DHCP).
// This router's DHCP is unreliable for the ESP32 (associates but never gets a
// lease), so a static IP on the same subnet is the reliable path here.
#define STATIC_IP "192.168.1.60" // e.g. "192.168.1.60"
#define STATIC_GATEWAY "192.168.1.1"
#define STATIC_SUBNET "255.255.255.0"

// ---------------------------------------------------------------------------
// Lyra server
// ---------------------------------------------------------------------------
// Host + port of the Node server (server/index.js). No scheme, no path.
//   - On your LAN: the Mac/PC's IP, e.g. "192.168.1.10", port 8080.
//   - Hosted:      "lyra.privseai.com", port 443 (set SERVER_USE_TLS 1).
#define SERVER_HOST "192.168.1.11"
#define SERVER_PORT 8090
#define SERVER_USE_TLS 0 // 1 => wss:// on SERVER_PORT (e.g. 443)

// Root CA used when SERVER_USE_TLS is 1. Default is ISRG Root X1 (Let's Encrypt),
// which lyra.privseai.com chains to via Cloudflare. Replace with your own CA PEM
// (from `openssl s_client -showcerts -connect HOST:443`) if it differs.
#define TLS_ROOT_CA                                                      \
    "-----BEGIN CERTIFICATE-----\n"                                      \
    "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\n" \
    "-----END CERTIFICATE-----\n"

// Persona id to start the call with (see `GET /api/profiles`). "lyra" is the
// default persona shipped in server/data/profiles.
#define PERSONA_ID "lyra"

// 1 = skip WiFi and run the mic level logger only (offline audio verification).
#define MIC_DEBUG_ONLY 0

// ---------------------------------------------------------------------------
// I2S + GPIO pins
// ---------------------------------------------------------------------------
#if BOARD_WAVESHARE_1_85C
#if WS_1_85C_REVISION >= 2
// Touch-LCD-1.85C V2: one duplex I2S bus + shared MCLK, I2C codecs.
#define I2S_BCLK 48
#define I2S_WS 38
#define I2S_DOUT 47 // ESP32 → ES8311 (speaker)
#define I2S_DIN 39  // ES7210 → ESP32 (microphone)
#define I2S_MCLK 2  // shared master clock for ES8311/ES7210
#define I2C_SDA 11  // shared internal I2C bus
#define I2C_SCL 10
#define SPK_PA_PIN 15 // amplifier enable; drive HIGH to hear audio
#define CODE_ES8311 1 // speaker codec needs I2C init
#define CODE_ES7210 1 // mic ADC needs I2C init
#else
// 1.85C V1: PCM5101 DAC (TX) + digital MEMS mic (RX), no MCLK.
#define I2S_BCLK 15
#define I2S_WS 2
#define I2S_DOUT 47
#define I2S_DIN 39
#define CODE_ES8311 0
#define CODE_ES7210 0
#define SPK_PA_PIN -1
#endif
#elif BOARD_WAVESHARE_1_85 == 2
// Touch-LCD-1.85 (non-C): two separate I2S buses, no MCLK, no I2C codec.
// Speaker: PCM5101 decoder on its own bus.
#define I2S_SPK_BCLK 48    // Speak_BCK
#define I2S_SPK_LRC 38     // Speak_LRCK
#define I2S_SPK_DOUT 47    // Speak_DIN
// Microphone: digital MEMS on its own bus. Measured on a rev 2.1 board via
// speaker→mic loopback at the bit level:
//   - the RX only streams in 32-bit STEREO slots (mono stalls after one fill);
//   - the sample sits in the HIGH 24 bits of the LEFT word (low byte 00);
//   - the RIGHT word is always 0x00000001 (a status/idle flag, not audio).
// So: read 32-bit stereo and take the LEFT slot, >>16 to int16.
#define I2S_MIC_BCLK 15    // MIC_SCK
#define I2S_MIC_WS 2       // MIC_WS
#define I2S_MIC_DIN 39     // MIC_SD
#define MIC_32BIT_STEREO 1 // 32-bit stereo slots, audio on the left slot
#define CODE_ES8311 0
#define CODE_ES7210 0
#define SPK_PA_PIN -1
#else
// Generic devkit: separate RX (mic) and TX (speaker) I2S buses.
#define I2S_MIC_BCLK 4
#define I2S_MIC_WS 5
#define I2S_MIC_DIN 6
#define I2S_SPK_BCLK 15
#define I2S_SPK_LRC 16
#define I2S_SPK_DOUT 7
#define MIC_32BIT_STEREO 0 // INMP441: 24-bit in 32-bit mono-left slots
#define CODE_ES8311 0
#define CODE_ES7210 0
#define SPK_PA_PIN -1
#endif

#ifndef MIC_32BIT_STEREO
#define MIC_32BIT_STEREO 0
#endif

// ES7210 PGA gain (dB). Two mic logs fused; 24-30 dB suits near-field speech.
#define MIC_GAIN_DB 30

// Energy gate (mean |sample| over one 200ms frame) below which a frame is
// treated as silence and not sent. The 1.85 board's MEMS mic is quiet, so this
// is low; raise it if idle hiss triggers false turns.
#define MIC_GATE 12

// ---------------------------------------------------------------------------
// Audio format — must match what the server expects from the browser client.
// ---------------------------------------------------------------------------
#define MIC_SAMPLE_RATE 16000 // Hz — AssemblyAI realtime wants 16 kHz
#define MIC_FRAME_MS 200      // server treats each binary frame as 200 ms
// => MIC_FRAME_SAMPLES = 3200 int16 samples = 6400 bytes per frame

// ---------------------------------------------------------------------------
// Button. The Waveshare 1.85C's only readable button is BOOT (GPIO0), which is
// also the download-mode strap: hold it while powering on to flash. Tap to
// start/end a call.
// ---------------------------------------------------------------------------
#define BUTTON_PIN 0
#define BUTTON_ACTIVE_LOW 1
