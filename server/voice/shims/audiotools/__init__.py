"""audiotools shim: seed-vc vendors `dac`, whose import graph pulls
`audiotools.{AudioSignal, STFTParams}` and `audiotools.ml.BaseModel`.

The real (descriptinc) audiotools is a heavy git-only build (ffmpeg, librosa pins,
torchaudio) and cannot be pip-installed on this Intel Mac. At *inference* time seed-vc
only imports these names — they are used by training-only loss/discriminator code that
never runs — so we provide import-safe stubs. Everything that would actually be
called at runtime raises NotImplementedError instead of silently misbehaving.
"""
__version__ = "0.0.0-shim"

from . import ml  # noqa: F401


def _unavailable(*args, **kwargs):  # pragma: no cover
    raise NotImplementedError(
        "audiotools shim: real audio I/O is unavailable here. "
        "Install descriptinc/audiotools from git if you need it."
    )


class STFTParams:
    """Mirror of audiotools.STFTParams (plain data holder)."""

    def __init__(self, window_length=None, hop_length=None, match_stride=False,
                 padding_mode="reflect"):
        self.window_length = window_length
        self.hop_length = hop_length
        self.match_stride = match_stride
        self.padding_mode = padding_mode

    def __repr__(self):  # pragma: no cover
        return (f"STFTParams(window_length={self.window_length}, "
                f"hop_length={self.hop_length}, "
                f"match_stride={self.match_stride}, "
                f"padding_mode={self.padding_mode!r})")


class AudioSignal:
    """Import-safe stub. seed-vc's inference path never constructs one."""

    def __init__(self, *args, **kwargs):  # pragma: no cover
        _unavailable()

    @classmethod
    def load_from_file_with_ffmpeg(cls, *args, **kwargs):  # pragma: no cover
        _unavailable()

    @classmethod
    def load_from_file(cls, *args, **kwargs):  # pragma: no cover
        _unavailable()
