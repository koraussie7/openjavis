"""resampy shim: OpenVoice imports it for `resample`; soxr does the work here."""
import numpy as np
import soxr

__version__ = "0.0.0-shim"


def resample(x, sr_orig, sr_new, axis=-1, **kwargs):
    y = soxr.resample(np.asarray(x, dtype=np.float32), int(sr_orig), int(sr_new), quality="HQ")
    return y if axis in (-1, 0) else np.moveaxis(y, 0, axis)
