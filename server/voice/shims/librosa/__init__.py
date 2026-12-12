"""Minimal `librosa` stand-in for OpenVoice on machines where librosa cannot build.

OpenVoice imports `librosa` for exactly two things:

  librosa.load(path, sr=...)          -> (float32 mono array, sr), resampled
  librosa.filters.mel(...)            -> (num_mels, n_fft//2+1) filter bank

librosa's own install needs llvmlite/numba, which has no working build on Intel
macOS here. soundfile reads the audio, soxr resamples it, and the mel bank is the
standard HTK/Slaney formula librosa itself uses. Put this directory BEFORE the
real package on sys.path (`PYTHONPATH=server/voice/shims`).

Only used when librosa is genuinely absent — a real librosa, if present, wins
because this shim is opt-in.
"""
import numpy as np
import soundfile as sf

__version__ = "0.0.0-shim"


def load(path, sr=None, mono=True, dtype="float32", **kwargs):
    """Read a file (or file object) and resample to `sr` if given.

    Must return a 1-D array when mono=True — librosa's contract. An earlier
    version returned (n, 1) because it read with always_2d=True and never
    squeezed; OpenVoice then treated the channel axis as time, and the
    converted audio came out unrelated to its input.
    """
    audio, orig = sf.read(path, dtype="float32", always_2d=True)
    if mono:
        audio = audio.mean(axis=1)          # (n,) — the shape callers assume
    if sr and sr != orig:
        import soxr
        audio = soxr.resample(audio, orig, sr, quality="HQ")
        orig = sr
    return np.asarray(audio, dtype=np.float32 if dtype == "float32" else dtype), int(orig)


class filters:  # noqa: N801 - mirrors librosa.filters
    """`librosa.filters.mel` only: the mel filter bank OpenVoice asks for."""

    @staticmethod
    def mel(sr, n_fft, n_mels=128, fmin=0.0, fmax=None, htk=False, norm="slaney", dtype=np.float32):
        if fmax is None:
            fmax = float(sr) / 2
        weights = _mel(sr, n_fft, n_mels, fmin, fmax, htk=htk, norm=norm)
        return weights.astype(dtype)


class util:  # noqa: N801 - mirrors librosa.util
    @staticmethod
    def pad_center(data, size, **kwargs):
        data = np.asarray(data)
        n = len(data)
        if n == size:
            return data
        if n > size:
            start = (n - size) // 2
            return data[start:start + size]
        left = (size - n) // 2
        right = size - n - left
        return np.pad(data, (left, right), mode="constant")

    @staticmethod
    def normalize(data, norm=np.inf, axis=0, threshold=None, fill=None):
        """Peak-normalize along ``axis`` (librosa.util.normalize 대체)."""
        data = np.asarray(data, dtype=np.float32)
        mag = np.abs(data)
        if norm in (np.inf, "inf", None):
            maxv = np.max(mag, axis=axis, keepdims=True)
        elif norm == 1:
            maxv = np.sum(mag, axis=axis, keepdims=True)
        else:
            maxv = np.sum(mag ** norm, axis=axis, keepdims=True) ** (1.0 / norm)
        if threshold is not None:
            maxv[maxv < threshold] = (fill if fill is not None else 1.0)
        return data / np.maximum(maxv, 1e-8)

    @staticmethod
    def tiny(x):
        """smallest usable value for dtype (librosa.util.tiny 대체)."""
        dtype = np.asarray(x).dtype
        if np.issubdtype(dtype, np.floating):
            return float(np.finfo(dtype).tiny)
        return 1.0


def _hz_to_mel(f):
    f = np.asarray(f, dtype=np.float64)
    return f / (200.0 / 3) if False else 2595.0 * np.log10(1.0 + f / 700.0)


def _mel_to_hz(m):
    m = np.asarray(m, dtype=np.float64)
    return 700.0 * (10.0 ** (m / 2595.0) - 1.0)


def _mel(sr, n_fft, n_mels, fmin, fmax, htk=False, norm="slaney"):
    fftfreqs = np.linspace(0, float(sr) / 2, int(1 + n_fft // 2), endpoint=True)
    mel_f = _mel_to_hz(np.linspace(_hz_to_mel(fmin), _hz_to_mel(fmax), n_mels + 2))
    fdiff = np.diff(mel_f)
    ramps = np.subtract.outer(mel_f, fftfreqs)
    weights = np.zeros((n_mels, int(1 + n_fft // 2)))
    for i in range(n_mels):
        lower = -ramps[i] / fdiff[i]
        upper = ramps[i + 2] / fdiff[i + 1]
        weights[i] = np.maximum(0, np.minimum(lower, upper))
    if norm == "slaney":
        enorm = 2.0 / (mel_f[2:n_mels + 2] - mel_f[:n_mels])
        weights *= enorm[:, np.newaxis]
    return weights
