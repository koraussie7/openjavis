# Lyra · ESP32-S3 voice client

A hardware client for the Lyra JEV server in this repo. It connects to the same
`/ws` endpoint the web page uses, streams microphone audio as 200 ms PCM16
frames, and plays the agent's `line` audio through a speaker — a standalone
"phone" for Lyra with no browser involved.

> **Current board: Waveshare ESP32-S3-Touch-LCD-1.85 rev 2.1.** See
> [`HANDOFF.md`](HANDOFF.md) for the full state, measured audio quirks, the
> known WiFi-AP blocker, and next steps.

```
 [Waveshare 1.85]  onboard MEMS mic --I2S0 RX--> ESP32-S3 --WiFi--> ws /ws --> server/index.js
 [4Ω speaker] <--PCM5101 DAC--I2S1 TX--   |
                    +--- {"type":"start","profile":"lyra"}
                    +--- 200 ms PCM16 frames  (binary)
                    <--- {"type":"line","text","audio":"<base64 WAV>"}
```

## Hardware

**Current target: Waveshare ESP32-S3-Touch-LCD-1.85 rev 2.1** — set in
[`config.h`](include/config.h) as `BOARD_WAVESHARE_1_85 == 2`. Audio is onboard,
no wiring (PCM5101 speaker DAC + digital MEMS mic, **no I2C codec**):

| | Value |
|---|---|
| Speaker (PCM5101) | I2S TX: BCLK **48**, LRC **38**, DIN **47** |
| Microphone (MEMS) | I2S RX: BCLK **15**, WS **2**, SD **39** |
| I2C devices (not audio) | TCA9554 @0x20, PCF85063 @0x51, QMI8658 @0x6B, touch @0x7E |
| Button | **BOOT (GPIO0)** |

### Measured audio facts (rev 2.1, verified by loopback)

Both directions were confirmed by playing a 1 kHz tone on the speaker and
capturing it on the mic:

- **Speaker works** — PCM5101 plays 16-bit mono I2S on the pins above.
- **Mic is 32-bit STEREO slots only.** In mono-LEFT mode the RX DMA **stalls
after the first buffer** (the classic "one good frame, then zeros"). Read it as
`I2S_SLOT_MODE_STEREO`.
- **The mic sample is in the RIGHT slot** (the left word is a `0`/`1` status
flag). It's 24-bit in the high bits and **quiet (~−40 dBFS)**, so the firmware
takes `right >> 12` (int16 with ~4× gain) and uses a low energy gate
(`MIC_GATE 12`).

### Alternative boards

- **Waveshare Touch-LCD-1.85C (the "C" variant)** uses ES8311 + ES7210 I2C
  codecs. Set `BOARD_WAVESHARE_1_85C 1` (`WS_1_85C_REVISION 2`); codec init is in
  `src/codec.cpp`. If `[codec] ES8311 FAILED` prints, the board has no I2C audio
  codec — use the non-C profile instead.
- **Generic ESP32-S3 devkit**: `BOARD_WAVESHARE_1_85C 0` and
  `BOARD_WAVESHARE_1_85 0`; wire an INMP441 + MAX98357A (pins in the `#else`
  branch of `config.h`).

## Software setup

1. **Install PlatformIO** (already present if `pio --version` works):
   ```sh
   brew install platformio        # or: pipx install platformio
   ```

2. **Point the client at your server.** Edit
   [`include/config.h`](include/config.h):
   ```c
   #define WIFI_SSID     "your-ssid"
   #define WIFI_PASSWORD "your-pass"
   #define SERVER_HOST   "192.168.1.10"   // your Mac/PC LAN IP
   #define SERVER_PORT   8080
   #define SERVER_USE_TLS 0               // 1 + port 443 for the hosted domain
   #define PERSONA_ID    "lyra"
   ```
   Find the persona ids with `curl -s localhost:8080/api/profiles | jq '.[].id'`.

3. **Run the server** so the device has something to talk to (from the repo
   root):
   ```sh
   JEV_MODE=llm PORT=8080 node server/index.js
   ```
   Make sure your Mac's firewall allows inbound `:8080` from the LAN.

4. **Build, flash, monitor:**
   ```sh
   ./scripts/esp32-flash.sh
   ```
   or manually:
   ```sh
   cd firmware/esp32
   pio run -t upload
   pio device monitor        # 115200 baud
   ```

   The serial log shows the board, codec, WiFi, the WS handshake, each `line`
   transcript, and audio playback timing:
   ```
   === Lyra JEV · Waveshare client ===
   [board] Touch-LCD-1.85 (PCM5101 + MEMS mic, no I2C codec)
   [codec] none needed (PCM5101 + digital MEMS mic)
   [wifi] connected, IP=192.168.1.60 RSSI=-48
   [ws] connected
   [ws] -> {"type":"start","profile":"lyra"}
   [ws] <- ready
   [ws] <- persona: Lyra
   [ws] <- line: Hi — I'm Lyra. What's on your mind?
   [audio] playing 2.3s @ 16000Hz 1ch
   ```
   For the 1.85C you'd instead see `[codec] ES8311 ok` / `[codec] ES7210 ok`.
   If a codec prints `FAILED`, the board revision flag is wrong.

## Using it

- A call **auto-starts on boot**. Speak; the server's VAD turns your speech into
  user turns and Lyra replies.
- Press **BOOT (GPIO0)** to hang up / start a new call.
- All `line` audio is played as it arrives. Playback is blocking (simple), which
  is fine for the short spoken lines the server sends.

## Notes & limits

- **Board pins are fixed.** Do not use GPIO19/20 (USB), or E5–E8 on the side
  header (TCA9554 expander), as GPIO. GPIO10/11 are the shared I2C bus. The only
  readable button is **BOOT (GPIO0)**, which is also the flash/download strap.
- **V2 codec init** (`src/codec.cpp`) is ported from Espressif's `esp_codec_dev`
  and hard-codes 16 kHz / 16-bit / stereo slots / slave mode with MCLK = 4.096
  MHz. If you hear nothing, check `[codec]` lines and mic gain `MIC_GAIN_DB`.
- **Sample format must stay 16 kHz mono PCM16, 200 ms frames.** That is what
  `server/session.js` expects (`onFrame`). The mic reads 32-bit stereo slots and
  the right slot is converted to mono int16 on-device.
- **WiFi gotcha seen on this AP (`3903.A2`):** the ESP32 sends 802.11 auth and
  the AP never replies (`WIFI_REASON_AUTH_EXPIRE`), so it never joins even though
  a scan sees it at −46 dBm. DHCP can also stall. Mitigations to try on the
  router: a **2.4 GHz-only** SSID, **WPA2-PSK only** (not mixed WPA2/WPA3), and
  **PMF/802.11w off**. A phone hotspot in "Maximize Compatibility" mode works
  reliably. Set `STATIC_IP`/`STATIC_GATEWAY` in `config.h` if DHCP misbehaves.
- **TLS:** with `SERVER_USE_TLS 1` the firmware validates the server against
  `TLS_ROOT_CA` in `config.h` — by default ISRG Root X1 (Let's Encrypt), which
  `lyra.privseai.com` chains to via Cloudflare. If you point at a host with a
  different CA, replace `TLS_ROOT_CA` with your own PEM chain.
- **sim vs llm mode:** in `JEV_MODE=sim` the server emits canned lines and a
  sine-tone "voice"; in `llm`/`full` you get real text and TTS audio. Either
  way the wire format is identical, so the device works in all modes.
- **No browser VAD parity:** the web client lets the user mute/unmute and sends
  frames continuously; this firmware sends only frames above an energy gate.
  Tune `MIC_GATE` in `config.h` for your mic/gain.
- **PSRAM:** the frame buffer and decoded WAVs are heap-allocated; the board's
  8 MB PSRAM gives plenty of headroom.

## File map

```
firmware/esp32/
  platformio.ini          build config (ESP32-S3, 16 MB, WebSockets lib)
  include/config.h        ← the only file you edit for setup (board, WiFi, server)
  include/codec.h         ES8311/ES7210 bring-up API
  include/audio.h         I2S mic/speaker API
  include/wav.h           RIFF/WAVE parser
  include/json_util.h     flat-JSON field + base64 helpers
  src/main.cpp            WiFi, WebSocket, call state, button
  src/codec.cpp           ES8311 (speaker) + ES7210 (mic) I2C init
  src/audio.cpp           duplex I2S capture/playback + resample
  src/wav.cpp             WAV → mono int16
  src/json_util.cpp       string/base64 extraction
scripts/esp32-flash.sh    build/flash/monitor wrapper
```
