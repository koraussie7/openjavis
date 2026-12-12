"""audiotools.ml shim — `dac` subclasses `ml.BaseModel` for its I/O stack.

At inference the subclass body only declares fields; no method from BaseModel is
executed. Provide a permissive base so class creation succeeds.
"""
try:  # pydantic v1 API (what dac expects)
    from pydantic.v1 import BaseModel as _PydanticBase  # type: ignore
except Exception:  # pragma: no cover - very old pydantic
    try:
        from pydantic import BaseModel as _PydanticBase  # type: ignore
    except Exception:
        _PydanticBase = object

from typing import ClassVar


class BaseModel(_PydanticBase):  # type: ignore
    """Permissive stand-in for audiotools.ml.BaseModel."""

    # (De)pickling exclusion hooks referenced by DAC modules. ClassVar keeps
    # pydantic v1 from turning these into model fields.
    INTERN: ClassVar[list] = []
    EXTERN: ClassVar[list] = []

    class Config:
        arbitrary_types_allowed = True
        extra = "allow"


class Accelerator:
    """`dac.utils` aliases `ml.Accelerator` at import. Never instantiated here."""

    def __init__(self, *args, **kwargs):  # pragma: no cover
        raise NotImplementedError("audiotools shim: Accelerator is training-only")
