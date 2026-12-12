# 110 서버에서 컴파일하기 (검증됨)

맥북(Intel x86_64)에서는 ESPHome 2026.11 을 설치할 수 없어 **110 리눅스 서버에서 컴파일**한다.
2026-12-04 실제로 빌드해 성공한 절차를 그대로 적는다.

## 결과 (실측)

```
INFO Successfully compiled program.
waveshare-audio.bin binary size 0xe9d60 bytes (957,792 B)
Smallest app partition 0x7c0000 — 88% free
RAM:   37.7% (128,923 / 341,760 B)
Flash: 11.8% (957,679 / 8,126,464 B)
```

산출물 (`/tmp/wa-check/.esphome/build/waveshare-audio/build/`):

| 파일 | 크기 | 용도 |
|---|---|---|
| `firmware.factory.bin` | 1,023,328 B | **USB 첫 플래시** (부트로더+앱 통합, 0x0) |
| `firmware.ota.bin` | 957,792 B | OTA(무선) 업데이트 |
| `waveshare-audio.bin` | 957,792 B | 앱 파티션만 |

컴파일 로그에는 `es7210`/`es8311` 컴포넌트가 포함되었고, **에러 없음**.

## 1회 준비 (110 서버)

```bash
ssh 110
uv venv /tmp/esphome-venv --python 3.12          # 3.12 필수 (기본 3.10 은 ESPHome 2026.11 미지원)
uv pip install --python /tmp/esphome-venv/bin/python esphome==2026.11.2
/tmp/esphome-venv/bin/esphome version            # 2026.11.2
```

> `pip` 로는 110 서버에서 10분이 지나도 설치가 끝나지 않는 경우가 있었다
> (esptool 의존성 해석 구간에서 멈춤). **`uv pip`** 로 설치하면 빠르다.
> 디스크 여유는 16 GB 정도 필요(빌드 캐시 ~1 GB + 툴체인).

## 설정 올리고 빌드

```bash
# 맥북에서
cd ~/openjavis && tar czf /tmp/openjavis-esp32.tgz esp32/waveshare-audio.yaml
scp /tmp/openjavis-esp32.tgz 110:/tmp/

# 110 에서
mkdir -p ~/openjavis/esp32 && cd ~/openjavis && tar xzf /tmp/openjavis-esp32.tgz
cp esp32/secrets.example.yaml esp32/secrets.yaml   # 실제 Wi-Fi 입력
/tmp/esphome-venv/bin/esphome config esp32/waveshare-audio.yaml    # Configuration is valid!
/tmp/esphome-venv/bin/esphome compile esp32/waveshare-audio.yaml
```

## 빌드한 펌웨어를 맥북으로 가져와 USB 플래시

보드는 **맥북**의 `/dev/cu.usbmodem14201` 에 꽂혀 있으므로, 110 에서 빌드한 bin 을
가져와 맥북에서 굽는다. ESPHome 에뮬레이션(설정만 전달)으로도 가능하다.

```bash
# 맥북에서 (가장 간단 — 설정·시크릿만 보내고 mac 에서 빌드)
cd ~/openjavis
~/.esphome-venv/bin/esphome run esp32/waveshare-audio.yaml --device /dev/cu.usbmodem14201

# 또는 110 빌드 산출물을 가져와서 굽기 (mac 에서 툴체인 없이)
scp 110:/tmp/wa-check/.esphome/build/waveshare-audio/build/firmware.factory.bin /tmp/
python3 -m esptool --chip esp32s3 -p /dev/cu.usbmodem14201 \
  write_flash 0x0 /tmp/firmware.factory.bin
```

원본으로 되돌리기:

```bash
python3 -m esptool --chip esp32s3 -p /dev/cu.usbmodem14201 \
  write_flash 0x0 ~/esp-backups/waveshare-audio-original-16MB.bin
```

## 주의

- 110 서버 기본 `python3` 은 **3.10** 이다. ESPHome 2026.11 은 3.12 필요 → `python3.12` 사용.
- 110 디스크 사용률은 **87%** (여유 16 GB). 빌드 캐시가 쌓이면 지운다:
  `rm -rf ~/openjavis/.esphome /tmp/wa-check/.esphome`
- `secrets.yaml` 은 서버에도 두지 않는다(빌드 직후 삭제). OTA/Makefile 로 자동화할 때만 임시 사용.
