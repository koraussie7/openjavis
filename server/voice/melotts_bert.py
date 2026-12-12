#!/usr/bin/env python3
"""BERT feature (kykim/bert-kor-base → ONNX) for MeloTTS-KR — Intel Mac CPU.

MeloTTS Korean 의 `korean.get_bert_feature()` 는 `japanese_bert.get_bert_feature`
(= HuggingFace transformers + torch) 를 쓰기 때문에 Intel Mac 에서 바로 돌지 않는다.
이 모듈은 vendor/melotts-kr-onnx/bert_kor.onnx (last_hidden_state, 768d) 를
onnxruntime 으로 실행해 같은 형태의 특징을 만든다.

특징 형태 (MeloTTS/JA 원본과 동일):
  phones = ["_"] + phs + ["_"],  모든 phone 이 word2ph[i] 개의 word 에 대응
  word2ph 원소 합 == len(phones)
  → 각 word 의 hidden state 를 자기 phone 개수만큼 평균 분배해 phone 축(길이 len(phones))으로 펼치고
    DROP_OUT(0.8) 클래스는 0 으로 마스킹한다.

ONNX 는 hidden states 만 반환(attention 출력 없음) → 도덕성 판단을 위한
attention probs 기반 마스킹은 생략하고, phone 별 word 귀속만 정확히 맞춘다.
"""
from __future__ import annotations
import os, json

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MODEL_DIR = os.environ.get("MELO_DIR", os.path.join(ROOT, "vendor", "melotts-kr-onnx"))
REFS = os.path.join(MODEL_DIR, "refs")

_SESSION = None
_TOKENIZER = None


def _session(model: str | None = None):
    global _SESSION
    if _SESSION is None:
        import onnxruntime as ort
        so = ort.SessionOptions()
        so.log_severity_level = 3
        _SESSION = ort.InferenceSession(
            model or os.path.join(MODEL_DIR, "bert_kor.onnx"), so,
            providers=["CPUExecutionProvider"])
    return _SESSION


def _tokenizer():
    global _TOKENIZER
    if _TOKENIZER is None:
        if REFS not in __import__("sys").path:
            __import__("sys").path.insert(0, REFS)
        from transformers import AutoTokenizer
        _TOKENIZER = AutoTokenizer.from_pretrained("kykim/bert-kor-base")
    return _TOKENIZER


def get_bert_feature(text: str, word2ph, device: str = "cpu", model: str | None = None):
    """text + word2ph → (1, 768, sum(word2ph)) float32 numpy.

    word2ph 는 g2p()가 돌려주는 토큰별 폰 개수 벡터(len == bert input_ids 길이,
    sum == len(phones)). 원본 MeloTTS(japanese_bert.get_bert_feature)와 동일하게
    [CLS]..[SEP] 전체 hidden state 를 word2ph 만큼 repeat 해 phone 축으로 펼친다.
    """
    import numpy as np

    tok = _tokenizer()
    enc = tok(text, return_tensors="np")
    ids = np.asarray(enc["input_ids"], dtype=np.int64)
    mask = np.asarray(enc["attention_mask"], dtype=np.int64)
    sess = _session(model)
    hidden = sess.run(None, {"input_ids": ids, "attention_mask": mask})[0][0]  # (T, 768)

    word2ph = list(word2ph)
    if hidden.shape[0] != len(word2ph):
        # 토크나이저 불일치 안전망: hidden 쪽을 word2ph 길이에 맞춘다.
        n = len(word2ph)
        if hidden.shape[0] > n:
            hidden = hidden[:n]
        else:
            pad = np.zeros((n - hidden.shape[0], hidden.shape[1]), dtype=hidden.dtype)
            hidden = np.concatenate([hidden, pad], axis=0)

    phone_level = np.repeat(hidden, np.asarray(word2ph, dtype=np.int64), axis=0)  # (sum(word2ph), 768)
    feat = np.ascontiguousarray(phone_level.T)[None, :, :].astype(np.float32)      # (1, 768, sum(word2ph))
    return feat
