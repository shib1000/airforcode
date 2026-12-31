"""Local, read-only readiness checks for Python, JavaScript, TypeScript and Go projects."""

__version__ = "0.1.0"

from .scan import scan

__all__ = ["scan"]
