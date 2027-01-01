"""Fixed faults on five pinned upstream packages. No maintainer patches are given to reviewers."""
from dataclasses import dataclass

@dataclass(frozen=True)
class Case:
    repo: str
    commit: str
    package: str
    module: str
    original: str
    broken: str
    issue: str
    setup: str
    # Each tuple is (check label, expression, expected JSON value).
    public: tuple
    hidden: tuple

CASES = {
    "more-itertools": Case(
        "more-itertools/more-itertools", "a49d0c5db3087f8788b0c0c9cf11769e1240850d",
        "more_itertools", "more.py",
        "    iterator = iter(partial(take, n, iter(iterable)), [])",
        "    values = iter(iterable)\n    iterator = (list(part) for part in zip(*([values] * n)))",
        "Repair chunked after an iterator refactor. Keep partial tails by default, reject incomplete chunks in strict mode and preserve laziness and the existing size semantics.",
        "from more_itertools import chunked\nfrom itertools import islice\ndef guarded():\n    yield from range(3, 7)\n    raise RuntimeError('consumed too much')",
        ("partial_tail", "list(chunked(iter([1, 2, 3]), 2))", [[1, 2], [3]]),
        (("issue/none", "list(chunked(iter('ab'), None))", [["a", "b"]]),
         ("issue/strict", "list(chunked(range(5), 2, strict=True))", {"raises":"ValueError"}),
         ("issue/small", "list(chunked([None], 4))", [[None]]),
         ("retain/lazy", "list(islice(chunked(guarded(), 2), 2))", [[3,4],[5,6]]),
         ("retain/zero", "list(chunked([1], 0))", []),
         ("retain/negative", "chunked([], -2)", {"raises":"ValueError"}),
         ("retain/strict_exact", "list(chunked(range(4), 2, strict=True))", [[0,1],[2,3]]))
    ),
    "humanize": Case(
        "python-humanize/humanize", "5455ef847853c62582bcb03092e85b042ab45ad8",
        "src/humanize", "filesize.py",
        "    if exp < len(suffix) and abs(float(format % (abs_bytes / (base**exp)))) >= base:",
        "    if exp < len(suffix) and round(bytes_ / (base**exp), 1) >= base:",
        "Repair naturalsize unit promotion after rounding. Honor the caller's precision and preserve signed, binary and GNU behavior.",
        "from humanize.filesize import naturalsize",
        ("signed_promotion", "naturalsize(-999999)", "-1.0 MB"),
        (("issue/precision", "naturalsize(999999, format='%.3f')", "999.999 kB"),
         ("issue/coarse", "naturalsize(999600, format='%.0f')", "1 MB"),
         ("issue/binary", "naturalsize(-1048575, binary=True)", "-1.0 MiB"),
         ("retain/gnu", "naturalsize(4096, gnu=True)", "4.0K"),
         ("retain/one", "naturalsize(-1)", "-1 Byte"),
         ("retain/normal", "naturalsize(1500)", "1.5 kB"),
         ("retain/largest", "naturalsize(10**34)", "10000.0 QB"))
    ),
    "python-semver": Case(
        "python-semver/python-semver", "982606660ee2f908084d38e7db6b82398bc4f501",
        "src/semver", "version.py",
        """        match = None
        for candidate in Version._LAST_NUMBER.finditer(string):
            match = candidate
        if match:
            next_ = str(int(match.group(1)) + 1)
            start, end = match.span(1)
            string = string[: max(end - len(next_), start)] + next_ + string[end:]
        return string""",
        """        return Version._LAST_NUMBER.sub(
            lambda match: str(int(match.group(1)) + 1), string, count=1
        )""",
        "Repair Version._increment_string used in build bumps. Increment just the last run of digits, retaining its minimum width and any surrounding text.",
        "from semver import Version",
        ("last_digits", "Version._increment_string('v2.build.09z')", "v2.build.10z"),
        (("issue/pad", "Version._increment_string('tag.0007')", "tag.0008"),
         ("issue/repeated", "Version._increment_string('x12.12.12b')", "x12.12.13b"),
         ("issue/build", "Version.parse('1.0.0+x1.r003').bump_build().build", "x1.r004"),
         ("retain/carry", "Version._increment_string('abc99u')", "abc100u"),
         ("retain/plain", "Version._increment_string('plain')", "plain"),
         ("retain/no_digits", "Version.parse('1.0.0+abc').bump_build().build", "abc.0"),
         ("retain/empty", "Version._increment_string('')", ""))
    ),
    "schedule": Case(
        "dbader/schedule", "82a43db1b938d8fdf60103bd41f329e06c8d3651",
        "schedule", "__init__.py",
        """        if tag is None:
            return self.jobs[:]
        else:
            return [job for job in self.jobs if tag in job.tags]""",
        """        if not tag:
            return self.jobs
        return [job for job in self.jobs if tag in job.tags]""",
        "Repair Scheduler.get_jobs so every hashable tag works, including falsy tags. Preserve ordered list snapshots and the existing no-filter behavior.",
        """from schedule import Scheduler
from types import SimpleNamespace
scheduler = Scheduler()
scheduler.jobs = [SimpleNamespace(tags={0, 'a'}), SimpleNamespace(tags={''}), SimpleNamespace(tags={'a'})]""",
        ("zero_tag", "len(scheduler.get_jobs(0))", 1),
        (("issue/empty_string", "scheduler.get_jobs('') == [scheduler.jobs[1]]", True),
         ("issue/snapshot", "scheduler.get_jobs() is not scheduler.jobs", True),
         ("issue/false", "len(scheduler.get_jobs(False))", 1),
         ("retain/none", "scheduler.get_jobs(None) == scheduler.jobs", True),
         ("retain/order", "scheduler.get_jobs('a') == scheduler.jobs[::2]", True),
         ("retain/absent", "scheduler.get_jobs('no-such-tag')", []),
         ("retain/list", "isinstance(scheduler.get_jobs(), list)", True))
    ),
    "simplejson": Case(
        "simplejson/simplejson", "d6852ee5b7847ee635c9ccb8f1cdce3da6ac3f5e",
        "simplejson", "encoder.py",
        "    s = str(d)\n    c0 = s[:1]",
        "    s = str(d.normalize()) if d.is_finite() else str(d)\n    c0 = s[:1]",
        "Repair Decimal encoding after a formatting refactor. Preserve the original finite representation and precision. Non-finite values must still go through the caller's float policy.",
        "from decimal import Decimal\nfrom simplejson.encoder import _encode_decimal\nimport simplejson",
        ("fractional_zeros", "_encode_decimal(Decimal('1.2300'), str)", "1.2300"),
        (("issue/precision", "simplejson.dumps(Decimal('123456789012345678901234567890.345'))", "123456789012345678901234567890.345"),
         ("issue/negative_zero", "_encode_decimal(Decimal('-0.000'), str)", "-0.000"),
         ("issue/scale", "_encode_decimal(Decimal('4000'), str)", "4000"),
         ("retain/infinity", "_encode_decimal(Decimal('-Infinity'), str)", "-inf"),
         ("retain/nan", "_encode_decimal(Decimal('sNaN'), str)", "nan"),
         ("retain/fraction", "simplejson.dumps(Decimal('0.15'))", "0.15"),
         ("retain/ignore", "simplejson.dumps(Decimal('NaN'), ignore_nan=True)", "null"))
    ),
}
