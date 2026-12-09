# 110 서버 키 위치 노트

> **이 문서에는 키 값이 없습니다. 위치만 기록합니다.**

## 조회 일자
- 2026-12-02 (러너 모드, 자리 비우기 전)
- SSH 별칭: `110` (또는 `p2p-110`, `110-monitor`) → `185.55.240.110`
- 키: `~/.ssh/id_ed25519_mac` (passphrase는 Keychain에 저장됨 → 자동 인증 성공)

## 서버 정보
- hostname: `p2p`
- OS: `Ubuntu 5.15.0-185-generic x86_64`
- 계정: `root`
- 다목적 production 호스트. `.env` 파일 ~40개 (maya, hermes, phantom, luckydanang, news-bot 등)

## Lyra / Jev / 음성 관련 키 후보

| 파일 | 포함 키 | 비고 |
|---|---|---|
| `/root/maya-adapter/.env` | `OPENROUTER_API_KEY` | **가장 유력**. 다른 Lyra-Jev 키 미존재 |
| `/root/voice-agent.bak.1795706903/.env` | `OPENROUTER_API_KEY` | `.bak` 백업본, 사용 중인지 불명 |
| `/root/.hermes/.env` (+ profiles/agent-{1..4}) | `OPENROUTER_API_KEY` 등 | **hermes 프로젝트용**, Lyra-Jev와 동일 키 공유 가능성 있음 |
| `/root/phantom/.env` | 후보 키 포함 | phantom 프로젝트 — Lyra-Jev와 무관 가능성 |

## .env.example 위치 (참고용)
- `/Users/brianyeon/CodeGPT/jev-interaction-clone/.env.example`
- `/Users/brianyeon/CodeGPT/jev-interaction-clone-2/.env.example`

## 자리 복귀 후 권장 가져오기 절차

```sh
# 1) SSH 접속 확인
ssh 110 'hostname'

# 2) Lyra-Jev 키 가져오기 (값은 화면에 1회만 표시, .env에 직접 write)
ssh 110 'grep -E "^(OPENROUTER_API_KEY|ELEVENLABS_API_KEY|ASSEMBLYAI_API_KEY|JEV_JUDGE_KEY|LLM_API_KEY|OPENVOICE_TTS_URL)=" /root/maya-adapter/.env'
```

가져온 후 `/Users/brianyeon/CodeGPT/jev-interaction-clone-2/.env`에 **수동으로** 채워 넣을 것.

## ⚠️ 자리 비우는 동안 하지 않은 것
- 어떤 키 값도 로컬로 복사하지 않음
- 어떤 키 값도 화면/파일에 출력하지 않음
- 키 값을 코드/문서/RUNBOOK에 평문으로 박지 않음
