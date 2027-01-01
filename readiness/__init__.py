"""Local, read-only readiness checks for Python, JavaScript, TypeScript and Go projects."""

__version__ = "0.3.0"

from .scan import scan

__all__ = ["scan"]
