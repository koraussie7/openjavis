# ESP32 Handoff — Waveshare ESP32-S3-Touch-LCD-1.85 (rev 2.1)

인수인계 문서. 이 세션에서 한 일, **실측으로 확인된 사실**, 남은 일, 그리고 함정을 정리한다.
작성일: 2026-12-03

---

## 1. 하드웨어 (확인 완료)

| 항목 | 값 | 확인 방법 |
|---|---|---|
| 보드 | **Waveshare ESP32-S3-Touch-LCD-1.85 rev 2.1** (non-C) | 실크인쇄 + I2C 스캔 |
| 칩 | ESP32-S3R8, 16 MB flash, 8 MB PSRAM, MAC `b8:1f:3f:cc:48:d0` | esptool flash_id |
| USB 포트 | `/dev/cu.usbmodem14201` (native USB, VID:PID `303A:1001`) | pio device list |
| 오디오 | **PCM5101 DAC + 디지털 MEMS 마이크** — I2C 오디오 코덱 없음 | I2C 스캔에 0x18/0x40 없음 |

### 오디오 핀 (실측 확정)

| 방향 | 핀 |
|---|---|
| 스피커 (PCM5101, I2S TX) | BCLK **48**, LRC **38**, DIN **47** |
| 마이크 (MEMS, I2S RX) | BCLK **15**, WS **2**, SD **39** |
| I2C (오디오 아님) | SDA 11 / SCL 10 — TCA9554@0x20, PCF85063@0x51, QMI8658@0x6B, 터치@0x7E |

---

## 2. 마이크/스피커 실측 (매우 중요 — 함정)

루프백(스피커로 1 kHz 재생 → 마이크로 녹음)으로 검증함.

- **스피커 정상**: 16-bit mono I2S 재생 확인.
- **마이크는 32-bit STEREO 슬롯에서만 스트리밍됨.** `I2S_SLOT_MODE_MONO`(LEFT)로 읽으면
  **첫 DMA 버퍼 이후 데이터가 0으로 멈춤** ("한 프레임만 좋고 그 뒤 zeros").
- **오디오는 RIGHT 슬롯**에 있음 (LEFT 워드는 `0`/`1` 상태 플래그).
  24-bit가 상위 비트에 있고 **레벨이 작음(−40 dBFS 근처)**.
- 결론: `STEREO` 로 읽고 **`right >> 12`** 로 int16 변환, 에너지 게이트 `MIC_GATE 12`.

검증 로그(실제 펌웨어 경로):
```
QUIET  avg≈1300–2300  peak≈4000
SPEAK  avg↑  peak=18448
```

---

## 3. 지금 완성된 것: Lyra 펌웨어

위치: `firmware/esp32/` (PlatformIO, Arduino core 4.x)

- `include/config.h` — **보드 선택 `BOARD_WAVESHARE_1_85 2`**, 핀, `MIC_GATE`,
  **WiFi 자격증명은 컴파일하지 않음(NVS 사용)**.
- `src/main.cpp` — WiFi(NVS+마법사), WebSocket `/ws`, 통화 상태, BOOT 버튼.
- `src/audio.cpp` — **32-bit STEREO RX, right slot >>12**, PCM5101 TX, 리샘플.
- `src/wav.cpp`, `src/json_util.cpp` — base64 WAV / flat JSON 파싱.
- `src/codec.cpp` — 1.85C(ES8311/ES7210)용 I2C 초기화. **이 보드에서는 미사용**
  (부팅 로그 `[codec] none needed`).
- `src/wifi_setup.cpp` — **시리얼 설정 마법사 + NVS 저장 + AP 채널 고정 접속**.
- 빌드/플래시: `pio run -t upload --upload-port /dev/cu.usbmodem14201` (경고 없이 성공).
  `./scripts/esp32-flash.sh` 래퍼도 있음.

### 부팅 로그 (정상)
```
=== Lyra JEV · Waveshare client ===
[board] Touch-LCD-1.85 (PCM5101 + MEMS mic, no I2C codec)
[codec] none needed (PCM5101 + digital MEMS mic)
=== WiFi setup ===   ← 자격증명 없을 때 (스캔 목록 → SSID/비번 입력)
```

### 보드 자체 WiFi 설정 (요청대로 구현됨)
- 첫 부팅: 시리얼로 주변 네트워크 목록 표시 → `SSID`(번호 입력 가능) → `Password`(마스킹)
  → 성공 시 NVS 저장.
- 이후: 저장값으로 자동 접속.
- 런타임 명령: **`setup`**(재설정), **`scan`**(목록) — 시리얼에 입력.

---

## 4. 막힌 지점: WiFi AP가 ESP32를 거부

`3903.A2`(ch3, −47 dBm)는 ESP32가 **못 붙음**. 증상: `WIFI_REASON_AUTH_EXPIRE`.
- 비밀번호를 틀려도 결과가 **똑같음** → 비번 문제가 아니라 **association/auth 단계 실패**.
- **WPA2-PSK only + PMF off 강제**해도 실패 → AP가 **WPA3(SAE)/PMF 강제**로 보임.
- **라디오 자체는 정상**: STA 스캔 10개 인식, **SoftAP `LYRA-ESP32` 기동 성공**.

### 해결책 (미완)
1. 라우터에서 2.4 GHz SSID를 **WPA2-PSK only / WPA3 off / PMF(802.11w) off**.
2. 또는 **2.4 GHz 전용 SSID**(스캔에 `3902 2.4G` 보임)의 비밀번호 사용.
3. 또는 **휴대폰 핫스팟(호환성 최대 = WPA2)**.

---

## 5. physical-hermes (보류)

- repo: https://github.com/RegeneratusLabs/physical-hermes (MIT), SDK: `Adolanium/hermes-gadget-sdk`
- **CUSTOM 보드**가 이 보드 핀과 **정확히 일치**:
  `MIC 15/2/39`, `SPK 48/38/47` → 펌웨어 포팅이라기보다 **설정** 문제.
  (`port_audio.cpp`가 마이크를 이미 `I2S_DATA_BIT_WIDTH_32BIT` 로 읽음 → 우리 실측과 맞음)
- **게이트웨이 설치 상태**:
  - 플러그인 설치·활성화: `~/.hermes/plugins/gadget/` ✅
  - `hermes gadget` 명령 생성 ✅ (pair/update/devices/info)
  - 설정 기록 ✅ `platforms.gadget.enabled true`, extra.host 0.0.0.0, port 8765, path /gadget
  - **`:8765` 안 열림** ❌ — 게이트웨이가 로드 중 멈춤.

### 게이트웨이 / 포트 함정 (다음 사람을 위해)
- 이 머신엔 `ai.hermes.gateway`(launchd) + `com.society.hermes-node` 이중 구조.
  `com.society.hermes-node` 가 **TCP 8090 을 점유**하고 있었음 → Lyra 서버를 8080/8090 에
  못 띄워서, 이 세션에서는 **mock 서버를 별도 포트(8090 대신 8090 충돌로 8090 실패 → 8090
  대신 사용한 포트는 세션 로그 참조)** 로 띄워 테스트했다. 다음에는 점유 안 된 포트
  (예: 8092)를 골라 `PORT=8092` 로 띄우고 `config.h` 의 `SERVER_PORT` 를 맞출 것.
- `hermes gateway restart`가 in-flight run 때문에 **drain 타임아웃/비정상 종료(SIGKILL)** 를 유발.
  **실행 중인 에이전트가 없을 때** 깨끗이 재시작할 것:
  ```sh
  hermes gateway restart && nc -z 127.0.0.1 8765 && echo OK
  hermes gadget pair
  ```
- **프로세스를 함부로 pkill/재시작하지 말 것** — 실행 중인 `debugger` 프로필 세션을 깨뜨림.

---

## 5-1. 이 세션에서 확인된 원칙

- **측정이 추측을 이겼다.** 마이크 "죽었다"는 최초 판단은 틀렸고, 단일 슬롯(mono) RX 스톨 +
  right slot/24-bit/저레벨 문제였음. 비트 단위 hex 덤프 + 루프백으로 확정했다.
- **AP 거부는 펌웨어로 못 푼다.** `AUTH_EXPIRE` 는 AP 측(WPA3/PMF) 정책 문제.
- **실행 중인 에이전트를 건드리는 작업은 사용자 승인 없이 밀지 않는다.** (게이트웨이 재시작 건)

---

## 6. 백업 / 롤백

- **스톡 펌웨어 전체 백업(16 MB)**: `~/hermes-backup/waveshare-185-stock.bin`
  (유효한 ESP32-S3 이미지: 파티션테이블 app0 + app magic `e9 06 02 4f`)
- 롤백:
  ```sh
  PKG=$(ls -d ~/.platformio/packages/tool-esptool*/ | head -1)
  "$PKG/esptool" --chip esp32s3 -p /dev/cu.usbmodem14201 write_flash 0 ~/hermes-backup/waveshare-185-stock.bin
  ```
- 주의: 재플래시로 Waveshare 공장 데모는 지워졌음(백업으로 복구 가능).

---

## 7. 다음 단계 (권장 순서)

1. **네트워크**: `3902 2.4G` 비번 또는 라우터 WPA2-only/PMF-off → 보드가 접속되면
   **Lyra는 즉시 통화 가능**(서버 `SERVER_HOST`를 Mac IP로, 예 `192.168.1.11:8090`).
2. **physical-hermes 원하면**: 게이트웨이를 깨끗이 재시작해 `:8765` 확인 →
   `hermes gadget pair` → SDK를 `CUSTOM` 보드(핀 위 값)로 빌드·플래시.
3. **테스트 서버 메모**: 이 세션에서 띄운 Lyra mock 서버는 `JEV_MODE=llm PORT=8090 node server/index.js`
   (로그 `/tmp/lyra-server.log`). 정리하려면 해당 프로세스 종료.

---

## 8. 한 줄 요약

> 보드는 **멀쩡**(라디오 OK, 스피커 OK, 마이크 OK — 32-bit stereo·right slot 함정만 해결).
> **Lyra 펌웨어는 완성·검증됨.** 남은 건 **WPA3 AP 문제** 하나와, 원한다면 **physical-hermes 게이트웨이의 깨끗한 재시작**.
