"""Coordinate bounded repairs in a caller-provided disposable checkout.

Benchmark tooling only. This is not part of the AIR product or its releases.

AIR remains read-only. Only explicit, trusted external adapters may edit code
or execute tests. No command is taken from the checkout or from a report.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def exchange(command, payload, timeout):
    output = subprocess.run([str(command)], input=json.dumps(payload), text=True,
                            capture_output=True, check=True, timeout=timeout)
    data = json.loads(output.stdout)
    if not isinstance(data, dict):
        raise ValueError("Adapter must return a JSON object")
    return data


def blocker(reason):
    if not isinstance(reason, str) or not reason.strip():
        raise ValueError("An unresolved decision needs a reason")
    if len(reason) > 500 or not reason.isprintable():
        raise ValueError("Use a one-line reason of at most 500 characters")
    return reason


class Workflow:
    def __init__(self, args, folder):
        self.args = args
        self.folder = folder
        self.original = None
        self.required = set()
        self.events = []

    def scan(self, *options):
        args = self.args
        cmd = [str(args.air), str(args.checkout), "--agent", "--diff", args.base,
               "--task", args.task, "--context-budget", str(args.context_budget),
               "--json", "-", *options]
        if self.original:
            cmd.extend(["--resolve", str(self.original)])
        for pattern in args.exclude:
            cmd.extend(["--exclude", pattern])
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=args.timeout)
        if result.returncode not in (0, 1):
            raise ValueError("AIR could not verify the checkout or supplied evidence. " + result.stderr[:500])
        return json.loads(result.stdout)

    def verify(self):
        plan = self.scan()["review"]
        tests = sorted(plan["tests"])
        if not tests:
            raise ValueError("No checks available for this change")
        payload = dict(checkout=str(self.args.checkout), snapshot=plan["snapshot"], tests=tests)
        results = exchange(self.args.test_adapter, payload, self.args.timeout)
        path = self.folder / "observations.json"
        path.write_text(json.dumps(results), encoding="utf-8")
        report = self.scan("--test-results", str(path))
        review = report["review"]
        if review["snapshot"] != plan["snapshot"]:
            raise ValueError("Source changed during verification")
        failures = [i for i, t in review["tests"].items() if t["status"] == "failed"]
        self.required.update(failures)
        if failures and self.original is None:
            self.original = self.folder / "failed.json"
            self.original.write_text(json.dumps(report), encoding="utf-8")
        self.events.append(dict(snapshot=review["snapshot"], status=review["status"],
                                failures=failures, counts=review["counts"]))
        return report

    def finish(self, state, reason, report):
        return dict(status=state, reason=reason, attempts=self.events,
                    required=sorted(self.required), review=report["review"])

    def decision(self, report, attempt):
        r = report["review"]
        if r["status"] == "passed":
            if self.original is None:
                return self.finish("passed", None, report)
            if r["resolution"]["status"] == "resolved" and self.required <= set(r["tests"]):
                return self.finish("resolved", None, report)
        if r["status"] != "failed":
            return self.finish("unresolved", "Required checks or a production change are missing.", report)
        if attempt == self.args.retries:
            return self.finish("unresolved", "Repair limit reached.", report)
        return None

    def edit(self, report):
        r = report["review"]
        feedback = dict(checkout=str(self.args.checkout), task=self.args.task,
                        context=report["guidance"]["text"], snapshot=r["snapshot"],
                        failures={k: t for k, t in r["tests"].items() if t["status"] == "failed"})
        answer = exchange(self.args.agent_adapter, feedback, self.args.timeout)
        if answer.get("decision") == "unresolved":
            return self.finish("unresolved", blocker(answer.get("reason")), report)
        if answer.get("decision") != "edited":
            raise ValueError("Expected edited or unresolved")
        if self.scan()["review"]["productionSnapshot"] == r["productionSnapshot"]:
            return self.finish("unresolved", "No new production edit.", report)
        return None

    def run(self):
        for attempt in range(self.args.retries + 1):
            report = self.verify()
            result = self.decision(report, attempt) or self.edit(report)
            if result:
                return result


def executable(name):
    path = Path(name)
    if not path.is_absolute() or not path.is_file():
        raise argparse.ArgumentTypeError("Pass the absolute path to a trusted executable")
    return path.resolve()


def arguments():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("checkout", type=Path)
    cli.add_argument("--air", type=executable, required=True)
    cli.add_argument("--test-adapter", type=executable, required=True)
    cli.add_argument("--agent-adapter", type=executable, required=True)
    cli.add_argument("--task", required=True)
    cli.add_argument("--base", default="HEAD")
    cli.add_argument("--retries", type=int, choices=range(1, 6), default=2)
    cli.add_argument("--timeout", type=int, default=120)
    cli.add_argument("--context-budget", type=int, default=4096)
    cli.add_argument("--exclude", action="append", default=[])
    args = cli.parse_args()
    args.checkout = args.checkout.resolve()
    if args.timeout < 1 or not args.checkout.is_dir():
        cli.error("Provide a disposable checkout and a positive timeout")
    for path in (args.air, args.test_adapter, args.agent_adapter):
        if args.checkout in path.parents:
            cli.error("Use trusted executables outside the checkout")
    return args


def main():
    args = arguments()
    try:
        with tempfile.TemporaryDirectory() as d:
            result = Workflow(args, Path(d)).run()
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(json.dumps(dict(status="incomplete", reason=str(exc))))
        return 2
    print(json.dumps(result))
    return int(result["status"] == "unresolved")


if __name__ == "__main__":
    sys.exit(main())
