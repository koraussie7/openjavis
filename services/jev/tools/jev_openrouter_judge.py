"""OpenRouter 로 Jev judge 프로토콜을 흉내내는 로컬 어댑터.

왜 필요한가:
  Jev 는 턴테이킹 판단(끼어들기/멈춤)을 위해 judge 를 요구한다. 기본은 typesafe.ai SaaS 로
  JEV_API_KEY 가 필요하다. 이 어댑터는 같은 프로토콜(POST {model,state,questions} -> {answers})
  을 OpenRouter LLM 으로 구현해, 별도 SaaS 가입 없이 대화를 돌게 한다.

  JEV_URL=http://127.0.0.1:8099/v1/systemone
  JEV_MODEL=openai/gpt-4o-mini
  JEV_API_KEY=<OpenRouter 키>       # Authorization 헤더로 그대로 받는다

한계(정직):
  typesafe.ai 는 ~100ms 에 확률을 돌려주도록 학습된 전용 모델이다. 이 어댑터는 일반 LLM 으로
  같은 JSON 을 만들게 하는 것이라 **더 느리고 확률 품질도 낮다**. 턴테이킹이 조금 둔해질 수
  있다. 대화 자체는 정상 동작한다.

실행: .venv/bin/python tools/jev_openrouter_judge.py   (기본 127.0.0.1:8099)
"""
from __future__ import annotations
import json, os, re
import httpx
from fastapi import FastAPI, Header, HTTPException
from pydantic import BaseModel

OPENROUTER = "https://openrouter.ai/api/v1/chat/completions"
app = FastAPI(title="Jev judge (OpenRouter adapter)")

class Q(BaseModel):
    choice: str | None = None
    probabilities: dict[str, float] | None = None

class JudgeIn(BaseModel):
    model: str = "openai/gpt-4o-mini"
    state: object = None
    questions: dict = {}

SYS = (
    "You are a turn-taking judge for a spoken dialogue system. "
    "For each named question you get a set of choices. Answer with JSON only, no prose: "
    '{"answers":{"<name>":{"choice":"<one choice>","probabilities":{"<choice>":<p>,...}}}} '
    "Probabilities must sum to 1. Prefer the most likely single choice."
)

@app.get("/health")
async def health():
    return {"ok": True}

@app.post("/v1/systemone")
async def systemone(body: JudgeIn, authorization: str | None = Header(default=None)):
    key = (authorization or "").removeprefix("Bearer ").strip() or os.getenv("JEV_API_KEY", "")
    if not key:
        raise HTTPException(status_code=401, detail="JEV_API_KEY / Authorization 없음")
    # state 는 오디오 특징 배열 등으로 매우 클 수 있다. 판단에 필요한 "questions" 를
    # 중심으로, state 는 1KB 로 잘라 넣어 프롬프트 크기를 제한한다(타임아웃 방지).
    st = json.dumps(body.state, ensure_ascii=False)
    if len(st) > 1024:
        st = st[:1024] + "…(truncated)"
    user = f"state: {st}\nquestions: " + json.dumps(body.questions, ensure_ascii=False)
    payload = {
        "model": body.model,
        "messages": [{"role": "system", "content": SYS}, {"role": "user", "content": user}],
        "temperature": 0, "provider": {"order": ["groq", "openai"], "allow_fallbacks": True},
        "max_tokens": 120,
        "response_format": {"type": "json_object"},
    }
    async with httpx.AsyncClient(timeout=6, trust_env=False) as c:
        r = await c.post(OPENROUTER, headers={"Authorization": f"Bearer {key}"}, json=payload)
    if r.status_code != 200:
        raise HTTPException(status_code=502, detail=f"openrouter {r.status_code}: {r.text[:200]}")
    txt = r.json()["choices"][0]["message"]["content"]
    try:
        ans = json.loads(txt)
    except Exception:
        m = re.search(r"\{.*\}", txt, re.S)
        ans = json.loads(m.group(0)) if m else {"answers": {}}
    answers = ans.get("answers", ans)
    # 각 질문에 choice/probabilities 가 없으면 보정
    for name, q in (body.questions or {}).items():
        a = answers.get(name) or {}
        if "choice" not in a:
            a["choice"] = (a.get("probabilities") and max(a["probabilities"], key=a["probabilities"].get)) or next(iter(a), "no")
        if "probabilities" not in a:
            a["probabilities"] = {a["choice"]: 1.0}
        answers[name] = a
    return {"answers": answers}

if __name__ == "__main__":
    import uvicorn
    uvicorn.run(app, host=os.getenv("JUDGE_HOST", "127.0.0.1"), port=int(os.getenv("JUDGE_PORT", "8099")))
