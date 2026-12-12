# CosyVoice3 Windows 설치·검증 가이드 (RTX 3060)

> 목적: 한국어 음성 복제 TTS 를 원격 GPU(Windows + RTX 3060)에서 돌리고,
> Mac 의 `ol-server` 가 OpenAI 호환 API 로 호출한다.
>
> **한국어가 최우선**이므로 CosyVoice3 를 선택했다:
> 9개 언어에 **Korean 명시**, zero-shot + **cross-lingual** 복제, 0.5B(3060 12GB 여유).

## 0. 전제

| 항목 | 요구 |
|---|---|
| OS | **Windows 10/11** (공식 지원: requirements 에 `sys_platform == 'win32'` 분기 존재) |
| GPU | RTX 3060 (12GB 권장, 8GB도 가능) |
| 드라이버 | NVIDIA 최신 (CUDA 12.1 호환) |
| Python | **3.10** (3.13 불가) |
| 디스크 | 모델 ~3GB + 의존성 ~8GB |

## 1. Miniconda 설치

```powershell
winget install -e --id Anaconda.Miniconda3
```
설치 후 **Anaconda Prompt** 를 새로 연다(환경변수 반영).

## 2. 환경 생성

```powershell
conda create -n cosyvoice -y python=3.10
conda activate cosyvoice
python -c "import sys; print(sys.version)"
```

## 3. CosyVoice 소스

```powershell
cd C:\
git clone --recursive https://github.com/FunAudioLLM/CosyVoice.git
cd CosyVoice
```

`--recursive` 가 중요하다(Matcha-TTS 서브모듈).

## 4. 의존성

```powershell
pip install torch torchaudio --index-url https://download.pytorch.org/whl/cu121
pip install -r requirements.txt
```

> requirements 에 `deepspeed`/`onnxruntime-gpu` 는 **linux 전용**으로 표시돼 있어
> Windows 에서는 자동 제외된다. 그대로 두면 된다.

### 문제가 생기면

| 증상 | 해결 |
|---|---|
| `pynini`/`WeTextProcessing` 빌드 실패 | `pip install wetext` 로 대체(README: ttsfrd 없으면 wetext 기본) |
| `ttsfrd` wheel 설치 실패 | **건너뛴다.** README: "not necessary" |
| torch CUDA 인식 실패 | `python -c "import torch;print(torch.cuda.is_available())"` → False 면 드라이버 재설치 |

## 5. 모델 다운로드

```powershell
python -c "from modelscope import snapshot_download; snapshot_download('FunAudioLLM/Fun-CosyVoice3-0.5B-2512', local_dir='pretrained_models/Fun-CosyVoice3-0.5B')"
```

## 6. 한국어 합성 검증 (가장 중요)

```powershell
python - <<'PY'
import sys, torch, torchaudio
sys.path.append('third_party/Matcha-TTS')
from cosyvoice.cli.cosyvoice import CosyVoice3

m = CosyVoice3('pretrained_models/Fun-CosyVoice3-0.5B')
print('loaded, sample_rate =', m.sample_rate)

# 1) 기본 한국어 합성
for i, out in enumerate(m.inference_sft('안녕하세요, 반갑습니다.', '中文女')):
    torchaudio.save(f'ko_{i}.wav', out['tts_speech'], m.sample_rate)
    print('saved ko_%d.wav' % i)
PY
```

> `inference_sft` 의 화자 이름은 모델에 따라 다르다. 없으면 `inference_zero_shot` 사용.

## 7. 음성 복제 검증

```powershell
python - <<'PY'
import sys, torchaudio
sys.path.append('third_party/Matcha-TTS')
from cosyvoice.cli.cosyvoice import CosyVoice3
m = CosyVoice3('pretrained_models/Fun-CosyVoice3-0.5B')

prompt = 'my_voice_10s.wav'     # 10~30초 한국어 샘플
prompt_text = '녹음한 문장 그대로'   # 프롬프트의 실제 내용

for i, out in enumerate(m.inference_zero_shot(
        '안녕하세요, 제 목소리로 말하고 있습니다.', prompt_text, prompt, stream=False)):
    torchaudio.save(f'clone_{i}.wav', out['tts_speech'], m.sample_rate)
    print('saved clone_%d.wav' % i)
PY
```

**이 `clone_0.wav` 를 들어보고 판단한다.** 이게 전체 계획의 성패를 가른다.

## 8. API 서버 (Mac 이 호출할 것)

`server.py`:

```python
import io, os, sys, torch, torchaudio, uvicorn
from fastapi import FastAPI, UploadFile, File, Form, HTTPException
from fastapi.responses import Response
sys.path.append('third_party/Matcha-TTS')
from cosyvoice.cli.cosyvoice import CosyVoice3

app = FastAPI()
M = CosyVoice3('pretrained_models/Fun-CosyVoice3-0.5B')
TOKEN = os.environ.get('COSY_TOKEN', '')

def check(auth: str | None):
    if TOKEN and auth != f'Bearer {TOKEN}':
        raise HTTPException(401, 'bad token')

@app.get('/health')
def health():
    return {'ok': True, 'sample_rate': M.sample_rate, 'cuda': torch.cuda.is_available()}

@app.post('/v1/audio/speech')
async def speech(
    text: str = Form(...),
    prompt_audio: UploadFile | None = File(None),
    prompt_text: str = Form(''),
    auth: str | None = None,
):
    check(auth)
    chunks = []
    if prompt_audio:
        p = f'/tmp/prompt_{os.getpid()}.wav'
        open(p, 'wb').write(await prompt_audio.read())
        gen = M.inference_zero_shot(text, prompt_text, p, stream=False)
    else:
        gen = M.inference_sft(text, '中文女', stream=False)
    for out in gen:
        chunks.append(out['tts_speech'])
    wav = torch.cat(chunks, dim=1)
    buf = io.BytesIO()
    torchaudio.save(buf, wav, M.sample_rate, format='wav')
    return Response(buf.getvalue(), media_type='audio/wav')

if __name__ == '__main__':
    uvicorn.run(app, host='0.0.0.0', port=8004)
```

```powershell
$env:COSY_TOKEN="<임의의 긴 문자열>"
python server.py
```

## 9. 방화벽

```powershell
New-NetFirewallRule -DisplayName "CosyVoice 8004" -Direction Inbound -LocalPort 8004 -Protocol TCP -Action Allow
```

> **토큰 없이 열지 마라.** 사용자 목소리가 오가는 포트다. 가능하면 LAN 한정
> (`-RemoteAddress 192.168.0.0/16`).

## 10. Mac 에서 확인

```bash
curl http://<WINDOWS_IP>:8004/health
curl -X POST http://<WINDOWS_IP>:8004/v1/audio/speech \
  -H "auth: Bearer <TOKEN>" \
  -F "text=안녕하세요" -o test.wav
```

## 판정 기준

| 항목 | 목표 |
|---|---|
| `/health` 응답 | 즉시 |
| 1문장 합성 지연 | **< 1.5초** (3060 fp16) |
| 한국어 발음 | STT(zipformer-korean)로 왕복해 **정확히 인식** |
| 복제 유사도 | 육안/청취로 "같은 사람" 인식 가능 |

**셋 중 하나라도 실패하면 모델을 바꾼다**(MeloTTS-Korean 등).
