"""Command line entry point for python -m readiness."""

import argparse
from pathlib import Path
import sys

from . import __version__
from .output import as_html, as_json, terminal
from .scan import scan


def arguments():
    parser = argparse.ArgumentParser(
        prog="readiness", description="AIR for Code Python reference for Python, JavaScript, TypeScript and Go.",
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("target", nargs="?", default=".", help="directory or source file (default: .)")
    parser.add_argument("--html", metavar="FILE", type=Path, help="write a standalone interactive report")
    parser.add_argument("--json", metavar="FILE", type=Path, help="write structured evidence, or - for stdout")
    parser.add_argument("--language", type=str.lower, action="append",
                        choices=["python", "javascript", "typescript", "go"],
                        help="limit analysis to these languages (repeatable)")
    parser.add_argument("--coverage", metavar="FILE", action="append", type=Path,
                        help="coverage.py or Istanbul JSON, or Go coverprofile (repeatable)")
    parser.add_argument("--baseline", metavar="FILE", type=Path, help="compare against an earlier JSON scan")
    parser.add_argument("--exclude", metavar="GLOB", action="append", default=[],
                        help="skip a name or relative path (repeatable)")
    parser.add_argument("--fail-on", choices=["high", "guided", "regression"],
                        help="return 1 on this priority or worse, or a regression")
    args = parser.parse_args()
    if args.fail_on == "regression" and not args.baseline:
        parser.error("--fail-on regression requires --baseline")
    return args


def check_outputs(args):
    inputs = {Path(p).resolve() for p in (args.target, args.baseline, *(args.coverage or [])) if p}
    for path, ext in ((args.html, ".html"), (args.json, ".json")):
        if not path or (ext == ".json" and str(path) == "-"):
            continue
        check_destination(path, ext, inputs)


def check_destination(path, ext, inputs):
    if path.suffix.lower() != ext or path.is_symlink() or path.resolve() in inputs:
        raise ValueError(f"Choose a separate {ext} output path, not an input or symbolic link.")
    if path.exists():
        check_existing(path)


def check_existing(path):
    if not path.is_file():
        raise ValueError(f"Output is not a regular file: {path}")
    with path.open("rb") as header:
        prefix = header.read(120).replace(b"\r\n", b"\n")
    report_headers = (
        b'<!doctype html>\n<!-- AIR for Code / offline report -->',
        b'{\n  "schema": 1,\n  "project":',
    )
    if prefix and not prefix.startswith(report_headers):
        raise ValueError(f"Refusing to overwrite unrelated file: {path}")


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def status(report, gate):
    if report["issues"] or not report["files"]:
        return 2
    counts = report["summary"]["counts"]
    if gate == "regression":
        return int(bool(report["comparison"]["regressions"]))
    if gate == "guided":
        return int(bool(counts["High"] or counts["Guided"]))
    return int(gate == "high" and bool(counts["High"]))


def main():
    args = arguments()
    try:
        check_outputs(args)
        report = scan(args.target, exclude=args.exclude, coverage=args.coverage, baseline=args.baseline,
                      languages=args.language)
        if args.html:
            write(args.html, as_html(report))
        if args.json and str(args.json) != "-":
            write(args.json, as_json(report))
        if str(args.json) == "-":
            sys.stdout.write(as_json(report))
        else:
            print(terminal(report))
            if args.html:
                print(f"\nInteractive report: {args.html.resolve()}")
        return status(report, args.fail_on)
    except (ValueError, OSError, RuntimeError) as error:
        print(f"readiness: {error}", file=sys.stderr)
        return 2


def cli():
    # A zipapp entry point must set its exit status explicitly.
    sys.exit(main())


if __name__ == "__main__":
    cli()
