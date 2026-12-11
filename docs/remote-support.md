# 원격 지원 연동 — Slipstream (MIT)

## 왜 Slipstream 인가

유저의 **로컬 디바이스 원격 지원** 요구를 충족하는 후보를 3개 비교했다(모두 MIT):

| 저장소 | 라이선스 | 성숙도 | 판정 |
|---|---|---|---|
| **[Psychronic-Games/Slipstream-Remote](https://github.com/Psychronic-Games/Slipstream-Remote)** | ✅ MIT | 출시급(Windows 7~11·macOS·Linux·Android) | ✅ **선택** |
| [waricgo/DirectDesk](https://github.com/waricgo/DirectDesk) | ✅ MIT | 릴리스 | 대안(비밀번호 없음 → 개인 자동접속) |
| [KronosHub/Kronos-Remote-Support](https://github.com/KronosHub/Kronos-Remote-Support) | ✅ MIT | ⚠️ 프로토타입(TURN 없음) | 비권장 |

선택 근거: **9자리 ID + 1회용 비밀번호**(TeamViewer UX) · **`slipstream host` 헤드리스** · Allow 게이트(오남용 방지) · 진단·원격터미널 내장 · 자체 station 가능.

## 라이선스 — GPL 문제 해소

- nndesk(GPL-3)를 쓰면 MIT를 포기해야 했으나, **Slipstream 은 MIT** → 저장소 라이선스 유지.
- 연동 방식: **프로세스로 실행만** 한다(링크·코드 복사 없음). `NOTICE` 에 고지.

## 실측 (2026-12-10, v0.44.0)

```
$ slipstream host
2026-12-10 11:53:15  INFO endpoint bound endpoint=a6570ced57954f...
hosting; endpoint a6570ced57954f65570dc2ff075297444ba7b528a04b9b2ab08f2c83d5067758
PASSWORD db3ytj
server   NotConfigured

$ slipstream info
endpoint id  : 061dd7862ba2ada3ce00b09f80072d36c377de2e3e597b56b1e96e15ace69131
server       : https://public.slipstreamremote.com (built-in public station)
```

**비밀번호는 세션마다 회전**한다(`db3ytj` → 다음 기동시 `spr8d4`).

## 구현 — `ol-remote` 크레이트

| 파일 | 내용 |
|---|---|
| `RemoteState` | `running, endpoint, password, server, pid, error` (UI 표시용) |
| `absorb_line()` | `host` 출력 실시간 파싱 — **순수 함수** |
| `parse_info()` | `slipstream info` 파싱 — 순수 함수 |
| `resolve_bin()` | `SLIPSTREAM_BIN` → `~/.openjavis/bin/...` → PATH |
| `RemoteHost` | `start / stop / state / info` (tokio, `kill_on_drop`) |

## API

```bash
GET  /api/remote/info    # 설정된 endpoint/서버
POST /api/remote/start   # host 기동 → { running, pid }
GET  /api/remote/state   # → { running, endpoint, password, server, pid }
POST /api/remote/stop    # 종료 + 상태 리셋
```

### 실제 검증 결과

```
GET  /api/remote/info  → {"running":false,"endpoint":"061dd786…9131","server":"https://public.slipstreamremote.com …"}
POST /api/remote/start → {"running":true,"pid":24339}
GET  /api/remote/state → {"running":true,"endpoint":"061dd786…9131","password":"spr8d4","pid":24339}
POST /api/remote/stop  → {"running":false}   (자식 프로세스 잔여 없음)
```

## 테스트

`ol-remote` **8개 통과** — 실제 host/info 출력 캡처로 검증:
`absorbs_real_host_output` · `is_not_ready_until_both_endpoint_and_password` · `info_parses_endpoint_and_server` · `unregistered_device_is_not_an_endpoint` · `error_line_is_surfaced` · `blank_lines_are_ignored` · `display_code_is_grouped_9_digits` · `display_code_falls_back_for_non_hex`

## UI 연결 (다음)

원격 지원 화면:
1. **"원격 지원 받기"** → `POST /start` → **ID + 비밀번호 표시**(복사 버튼)
2. **"원격 접속하기"** → 상대 ID/비밀번호 입력 → `slipstream connect <id> --password <pw>`
3. 상대 Mac 에는 접속 허용 팝업(Allow) — 오남용 방지

## 주의

- **비밀번호는 1회용** — 세션마다 회전하며 UI 에서 명시해야 한다.
- 공용 station(`public.slipstreamremote.com`)을 쓰면 트래픽이 그쪽 경유. 자체 station(PHP 1폴더)도 가능.
- macOS 권한: **화면 기록**, **손쉬운 사용** 필요.
- 데이터 초기화: `stop` 시 상태를 비우므로 ID는 `info` 로 다시 읽는다.
