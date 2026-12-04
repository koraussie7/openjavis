# OpenJavis

집에서 쓰는 **로컬 음성 비서** — Waveshare ESP32-S3-AUDIO-Board (마이크·스피커·LCD)
+ ESPHome + Home Assistant 로 구성한다. 처리는 집 안 네트워크에서 끝나고,
외부 클라우드 STT/TTS 를 기본으로 쓰지 않는다.

> 이 저장소는 **비어 있는 상태에서 시작**했다 (2026-12-04, 원격 `koraussie7/openjavis`).

## 지금 상태

| 영역 | 상태 | 근거 |
|---|---|---|
| 보드 식별 | ✅ Waveshare ESP32-S3-AUDIO-Board, ESP32-S3 rev v0.2, 16MB flash / 8MB PSRAM | USB `Espressif "USB JTAG_serial debug unit"`, `/dev/cu.usbmodem14201` |
| 펌웨어 백업 | ✅ `~/esp-backups/waveshare-audio-original-16MB.bin` (16,777,216 B) | 파일 크기 확인 |
| 보드의 기존 펌웨어 | **xiaozhi** — 시리얼에서 `Project name: xiaozhi` 확인 | `/dev/cu.usbmodem14201` 로그 |
| ESPHome 설정 | 🚧 `esp32/waveshare-audio.yaml` — 원본 초안 오류 4건 수정 | `docs/board-notes.md` |
| 컴파일 | ✅ **110 서버에서 ESPHome 2026.11.2 로 성공** (`firmware.bin` 957 KB, RAM 37.7%, Flash 11.8%) | `docs/build-110.md` |
| 플래시 | ❌ 아직 안 함 | 보드는 맥북에 연결돼 있음 → `docs/build-110.md` 의 "덜어 오기" |
| 플래시 | ✅ **2026-12-04 USB 플래시 성공** | `docs/flash-2026-12-04.md` |
| I2C 칩 인식 | ✅ ES8311(0x18) / TCA9555(0x20) / ES7210(0x40) | 부팅 로그 `bus scan` |
| PSRAM | ✅ 8192 KB (octal, 80 MHz) | 부팅 로그 |
| 마이크(ES7210) | ✅ 초기화 완료(16kHz/16bit/gain 30dB×4) — **음성 인식은 아직** | 부팅 로그 |
| Wi-Fi | ❌ 자격증명 필요 | `tools/wifi-setup.sh` 팝업으로 입력 (`secrets.yaml`, 600) |
| **laya 통합** | ⚠️ **문법만 통과 / 실행 미검증** — import 2건·ESM 1건 결함 | `src/routes/layabridge.js`, `src/index.js`, `laya_bridge.py` |

## 컴파일 위치: 110 서버 (Intel Mac 에서는 불가)

**빌드는 110 리눅스 서버에서 한다.** 이 맥북은 Intel x86_64 라 ESPHome 2026.11 의
의존성(`cryptography==50.0.2`)을 설치할 수 없다. 110 서버에서 실제로 컴파일해
성공했다 — 절차·결과·파일 꺼내는 법은 [`docs/build-110.md`](docs/build-110.md).

## ESPHome 업그레이드 막힘 (Intel Mac)

설치된 ESPHome 은 **2026.10.2**, 설정은 `min_version: 2026.11.0` 이라 지금은 빌드가 거부된다.
업그레이드는 실패했다:

```
ERROR: Could not find a version that satisfies the requirement cryptography==50.0.2
       (from versions: ..., 48.0.1)
```

ESPHome 2026.11.2 가 `cryptography==50.0.2` 를 요구하는데, 이 **Intel(x86_64) 맥에는
50.x 바이너리 휠이 없고**, 소스 빌드(openssl 링크)도 끝까지 못 간다.
ESPHome 자체도 경고한다: *"Support for Intel Macs will end in ESPHome 2027.6.0"*.

선택지:

1. **다른 머신에서 컴파일** — Apple Silicon 맥 / Linux(IBM 110 서버 등)에서 `esphome run`.
   설정 파일은 하드웨어 독립적이므로 그대로 쓴다(현재 이 파일이 `esphome config` 를 **2026.10.2 로 통과**함을 확인).
2. **min_version 낮추기** — 2026.10.x 에서 컴파일. 단 2026.11 에서 바뀐 컴포넌트가 있으면
   깨질 수 있으므로 그때 `min_version`/API 를 맞춘다.
3. Intel Mac 에서 소스 빌드 강행 — openssl 헤더 설치 등 수작업 필요. 권장하지 않음.

## 왜 이 저장소가 따로 있는가

기존 `autotrading` 저장소와 무관한 **펌웨어/홈 오디오** 프로젝트다.
보드는 시리얼 포트(`/dev/cu.usbmodem14201`)를 쓰므로, 다른 프로그램이
그 포트를 잡고 있으면 플래시가 실패한다.

## 빠른 시작

```bash
# 0) Wi-Fi 자격증명 — 팝업 2단계로 입력 (비밀번호는 터미널에 출력되지 않는다)
bash tools/wifi-setup.sh          # esp32/secrets.yaml 생성(600)
bash tools/wifi-setup.sh --list   # 기억하는 SSID 목록만 보기

# 1) ESPHome 2026.11.x (컴파일은 110 서버 — docs/build-110.md)
~/.esphome-venv/bin/pip install -U esphome

# 2) 자격증명
cp esp32/secrets.example.yaml esp32/secrets.yaml && $EDITOR esp32/secrets.yaml

# 3) 설정 검사 (빌드 없이 YAML/핀/컴포넌트 검증)
~/.esphome-venv/bin/esphome config esp32/waveshare-audio.yaml

# 4) 굽기 — 원본 백업이 있는지 먼저 확인 (tools/board-info.sh)
~/.esphome-venv/bin/esphome run esp32/waveshare-audio.yaml --device /dev/cu.usbmodem14201

# 5) 로그
~/.esphome-venv/bin/esphome logs esp32/waveshare-audio.yaml
```

## 폴더

```
openjavis/
├── README.md
├── esp32/
│   ├── waveshare-audio.yaml
│   └── secrets.example.yaml
├── docs/
│   └── board-notes.md            # 핀·칩 매핑, 원본 대비 수정, 함정
├── tools/
│   └── board-info.sh             # 연결 보드/포트/백업 확인 (읽기 전용)
└── .gitignore
```

## 로드맵

- [ ] ESPHome 2026.11.x 업그레이드 → `esphome config` 통과
- [ ] ES7210 마이크 입력 레벨 확인 → HA voice assistant
- [ ] LCD (JD9853 1.54" 240x240) 표시
- [ ] 로컬 Whisper/Piper 어시스턴트 연결
- [ ] 버튼(볼륨-/재생/볼륨+) → HA 미디어 제어
- [ ] OTA 활성화 후 USB 의존 제거

계좌·거래와는 무관한 홈 디바이스 프로젝트입니다.
