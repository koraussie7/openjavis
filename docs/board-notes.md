# 보드 노트 — Waveshare ESP32-S3-AUDIO-Board

작성 2026-12-04. 아래는 **실측한 사실**과 **아직 확인 안 한 것**을 구분해 적는다.

## 1. 실측

| 항목 | 결과 | 방법 |
|---|---|---|
| USB 식별 | `Espressif` / `USB JTAG_serial debug unit` / idVendor 12346, idProduct 4097 | `ioreg -p IOUSB -l` |
| 시리얼 포트 | `/dev/cu.usbmodem14201` | `ls /dev/cu.usbmodem*` |
| 칩 | ESP32-S3 rev v0.2 (원본 설정/스키매틱 기준 — 부팅 로그로 재확인 예정) | 스키매틱/로그 |
| 기존 펌웨어 | **xiaozhi** — `I (102) app_init: Project name: xiaozhi` | 115200 baud 로 포트 읽기 |
| 원본 백업 | `~/esp-backups/waveshare-audio-original-16MB.bin`, **16,777,216 바이트** | `stat -f%z` |
| ESPHome | `2026.10.2` / PyPI 최신 **2026.11.2** | `esphome version`, pypi.org |
| 업그레이드 가능? | ❌ **Intel Mac 불가** — `cryptography==50.0.2` 휠 없음(최신 48.0.1) | `pip install --only-binary=:all: esphome==2026.11.2` |
| 칩 I2C 스캔 결과 | **미측정** (플래시 후 `i2c: scan: true` 로그에서 확인 예정) | — |

> 주의: 이 맥북에서는 `system_profiler SPUSBDataType` 이 아무것도 출력하지 않는다(이상 동작).
> USB 확인은 `ioreg -p IOUSB -l` 를 쓰자.

## 2. 핀 (공식 스키매틱 기준)

```
I2C   SDA GPIO11   SCL GPIO10
I2S   MCLK GPIO12  BCLK GPIO13  LRCLK GPIO14  DIN(마이크→SoC) GPIO15  DOUT(SoC→DAC) GPIO16
I2C   ES8311 (DAC/ADC) · ES7210 (4ch ADC, 기본 주소 0x40) · TCA9555 (주소 0x20)
TCA9555  EXIO8 앰프 enable / EXIO9 볼륨- / EXIO10 재생 / EXIO11 볼륨+
```

## 3. 원본 YAML 에서 고친 것 (모두 `esphome config` 로 재현한 오류)

| # | 원본 | 문제 | 수정 |
|---|---|---|---|
| 1 | `min_version: 2026.11.0` + 설치본 2026.10.2 | `Your ESPHome version is too old` — **검증 자체가 안 됨** | ESPHome 업그레이드 필요(유지) |
| 2 | `audio_dac: platform es8311` 에 `i2c_id` 없음 | DAC 를 I2C 로 설정 못 함 | `i2c_id: bus_a` |
| 3 | `media_player` 의 `format: PCM` | `Unknown value 'PCM', valid options are NONE/WAV/MP3/FLAC/OPUS` | `format: WAV` |
| 4 | 한글 `name:` 다수 (`버튼 - 재생/정지` 등) | 고유 ID 가 전부 `___-______` 로 변환 → **중복 ID 오류** | ASCII 이름, 표시명은 HA 에서 변경 |
| 5 | `microphone` 에 `mic_gain` | `[mic_gain] is an invalid option` | 제거(게인은 `audio_adc: es7210` 의 `mic_gain`) |
| 6 | I2S 핀을 출력/입력 두 버스에 각각 기재 | `Pin 12/13/14 is used in multiple places` | 버스 1개(`i2s_out`), speaker/microphone 이 공유 |
| 7 | 마이크 설정 없음 | 스피커만 있는 **반쪽 오디오** | `audio_adc: es7210` + `microphone`(external, `i2s_din_pin: GPIO15`, stereo) |
| 8 | `api:` 만 있고 `reboot_timeout` 기본 15분 | HA 가 꺼져 있으면 15분마다 재부팅 | `reboot_timeout: 0s` |

## 4. 아직 확인하지 않은 것 (빌드 후 첫 부팅에서 볼 것)

1. **ES7210 / ES8311 I2C 응답** — 부팅 로그의 `[i2c] Found 0x20, 0x40 ...` 와
   `es8311`/`es7210` 초기화 실패 메시지.
2. **마이크 레벨** — `microphone` 은 데이터를 받을 소비자(HA voice assistant, 또는
   `on_data` 로그 트리거)가 있어야 동작한다. 첫 단계에서는 `logger` 레벨 DEBUG 로
   I2S RX 가 시작되는지만 본다.
3. **스피커 출력** — HA `media_player` 로 아나운스 재생 또는 `speaker.play` 대신
   `esphome` 로그의 DAC 초기화 성공 여부. 실제 소리는 HA 연동 후.
4. **TCA9555 버튼/앰프** — `switch: Amp Output` 을 켰을 때 소리가 나는지(앰프 enable 확인).
5. **LCD JD9853** — 아직 설정 없음. 별도 컴포넌트 필요.

## 5. 플래시 전 체크리스트

- [ ] `~/esp-backups/waveshare-audio-original-16MB.bin` 존재(✅ 확인됨)
- [ ] ESPHome 2026.11.x 설치
- [ ] `esp32/secrets.yaml` 작성(`cp secrets.example.yaml secrets.yaml`)
- [ ] `esphome config esp32/waveshare-audio.yaml` → `Configuration is valid!`
- [ ] `/dev/cu.usbmodem14201` 을 **다른 프로그램이 점유하지 않는지** 확인
      (예: `lsof /dev/cu.usbmodem14201`)
- [ ] 첫 플래시는 USB 직결

되돌리기:

```bash
~/.esphome-venv/bin/python -m esptool --chip esp32s3 -p /dev/cu.usbmodem14201 \
  write_flash 0x0 ~/esp-backups/waveshare-audio-original-16MB.bin
```
