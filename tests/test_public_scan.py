"""Check public scan eligibility and reporting without fetching an external target."""
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

from scripts import public_scan as scan
from scripts import release

URL = "https://github.com/example/demo"
AIR_URL = "https://github.com/shib1000/airforcode"
META = dict(full_name="example/demo", visibility="public", private=False, disabled=False,
            default_branch="release/current")
COMMIT = "a" * 40


def snapshot(entries):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w:gz") as archive:
        for name, content in entries:
            member = tarfile.TarInfo(name)
            if content is None:
                member.type = tarfile.SYMTYPE
                member.linkname = "/etc/hosts"
                archive.addfile(member)
            else:
                member.size = len(content)
                archive.addfile(member, io.BytesIO(content))
    return stream.getvalue()


class PublicScan(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)

    def test_invalid_dispatch_never_fetches_or_echoes_credentials(self):
        value = "private-input-marker"
        event = self.folder / "event.json"
        event.write_text(json.dumps({"inputs": {"repository_url": URL + "?token=" + value}}))
        with patch.dict(os.environ, GITHUB_EVENT_PATH=str(event)), patch.object(scan, "fetch") as fetch:
            with self.assertRaises(ValueError) as caught:
                scan.main(self.folder / "scanner", self.folder / "output")
        fetch.assert_not_called()
        self.assertNotIn(value, str(caught.exception))
        self.assertFalse((self.folder / "output").exists())

    def test_scanner_gets_no_runner_credentials_or_input_files(self):
        env = dict(GH_TOKEN="private-marker", GITHUB_TOKEN="another-marker", GITHUB_EVENT_PATH="event")
        with patch.dict(os.environ, env), patch.object(scan.subprocess, "check_output") as version:
            version.return_value = b"airforcode 0.1.0"
            with patch.object(scan.subprocess, "run") as run, self.assertRaisesRegex(ValueError, "generate"):
                run.return_value.returncode = 1
                scan.execute("airforcode", self.folder / "repo", dict(repo="a/b", commit=COMMIT), "0.1.0", [])
        for call in (version, run):
            self.assertEqual(call.call_args.kwargs["env"], {"HOME": str(self.folder), "PATH": ""})
            self.assertEqual(call.call_args.kwargs["stderr"], scan.subprocess.DEVNULL)
        self.assertEqual(run.call_args.kwargs["stdout"], scan.subprocess.DEVNULL)

    def test_only_github_root_urls(self):
        for suffix in ("", "/", ".git", ".git/"):
            self.assertEqual(scan.repository(URL + suffix), "example/demo")
        for url in ("http://github.com/example/demo", URL + "/tree/main", URL + "?ref=x", URL + "#readme",
                    URL + ";echo", "https://github.com.example.com/a/b", "https://github.com/a/..",
                    "https://user:pass@github.com/a/b", "https://github.com/a/%2E%2E", "example/demo"):
            with self.subTest(url=url), self.assertRaises(ValueError):
                scan.repository(url)

    def test_private_disabled_and_renamed_repos_stop_before_snapshot(self):
        for changes in (dict(visibility="internal"), dict(private=True), dict(disabled=True),
                        dict(full_name="example/renamed")):
            with patch.object(scan, "fetch", return_value=json.dumps({**META, **changes})) as fetch:
                with self.assertRaises(ValueError):
                    scan.resolve(URL)
                self.assertEqual(fetch.call_count, 1)

    def test_requests_are_anonymous_bounded_and_do_not_redirect(self):
        with patch.object(scan, "build_opener") as opener:
            response = opener.return_value.open.return_value.__enter__.return_value
            response.read.return_value = b"12345"
            with self.assertRaisesRegex(ValueError, "size limit"):
                scan.fetch(URL, 4)
            opener.assert_called_once_with(scan.NoRedirect)
            request = opener.return_value.open.call_args.args[0]
            self.assertIsNone(request.get_header("Authorization"))
            self.assertIsNone(scan.NoRedirect().redirect_request(request, None, 301, "", {}, URL))
            response.read.assert_called_once_with(5)

    def test_reject_invalid_commit_and_version_mismatch(self):
        with patch.object(scan, "fetch", side_effect=[json.dumps(META), b"main"]) as fetch:
            with self.assertRaisesRegex(ValueError, "default-branch commit"):
                scan.resolve(URL)
            self.assertEqual(fetch.call_count, 2)
        with patch.object(scan.subprocess, "check_output", return_value=b"airforcode 0.1.0"):
            with self.assertRaisesRegex(ValueError, "version differs"):
                scan.execute("airforcode", self.folder / "repo", {}, "0.2.0", [])

    def test_unknown_or_unapproved_license_rejected(self):
        for license_id in (None, "NOASSERTION", "LicenseRef-Custom", "CC-BY-NC-4.0"):
            license_data = json.dumps({"license": {"spdx_id": license_id}})
            with patch.object(scan, "fetch", return_value=license_data), self.assertRaises(ValueError):
                scan.license_at("https://api.github.com/repos/example/demo", COMMIT)
        with patch.object(scan, "fetch", side_effect=HTTPError(URL, 404, "Missing", {}, None)):
            with self.assertRaisesRegex(ValueError, "No license"):
                scan.license_at("https://api.github.com/repos/example/demo", COMMIT)

    def test_archive_stays_in_one_folder_without_links(self):
        for name in ("root/../outside", "/absolute", "second/file", "root/back\\slash"):
            data = snapshot([("root/file", b"x"), (name, b"y")])
            with tempfile.TemporaryDirectory() as dest, tarfile.open(fileobj=io.BytesIO(data)) as archive:
                with self.assertRaises(ValueError):
                    scan.extract(archive, Path(dest))
        data = snapshot([("root/link", None), ("root/a/main.go", b"package main")])
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            scan.extract(archive, self.folder)
        self.assertFalse((self.folder / "link").is_symlink())
        self.assertEqual((self.folder / "a/main.go").read_bytes(), b"package main")

    def test_archive_budgets(self):
        data = snapshot([("root/alpha", b"abc"), ("root/beta", b"xyz")])
        with patch.object(scan, "MAX_ENTRIES", 1), tarfile.open(fileobj=io.BytesIO(data)) as archive:
            with self.assertRaisesRegex(ValueError, "Too many"):
                scan.extract(archive, self.folder)
        with patch.object(scan, "fetch", return_value=data), patch.object(scan, "MAX_EXPANDED", 10):
            with self.assertRaisesRegex(ValueError, "Expanded"):
                scan.download(dict(repo="example/demo", commit=COMMIT), self.folder / "source")

    def test_folder_names_are_literal_and_relative(self):
        self.assertEqual(scan.exclusions("  "), [])
        self.assertEqual(scan.exclusions("examples/, ./lib/demo, examples"), ["examples", "lib/demo"])
        for raw in ("/tmp", "..", "./", "x/../y", "a//b", "**", "a,b,", "--html", "a;echo", "x" * 1025):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                scan.exclusions(raw)

    def run_fixture(self, code, excluded="", extra_files=(), *, url=URL, use_air_defaults="true"):
        binary = Path(release.__file__).resolve().parents[1] / "target/release/airforcode"
        if not binary.is_file():
            self.skipTest("Build the release CLI first with make setup")
        version = release.current_version(binary.parents[2])
        event = self.folder / "event.json"
        inputs = {"repository_url": url, "exclude_folders": excluded, "use_air_defaults": use_air_defaults}
        event.write_text(json.dumps({"inputs": inputs}))
        env = dict(GITHUB_EVENT_PATH=str(event), AIR_VERSION=version, AIR_COMMIT="b" * 40, AIR_ARCHIVE_SHA256="c" * 64,
                   GITHUB_SHA="d" * 40, GITHUB_OUTPUT=str(self.folder / "output"),
                   GITHUB_STEP_SUMMARY=str(self.folder / "summary"))
        data = snapshot([("demo/main.py", code), ("demo/README.md", b"Demo"), *extra_files])
        repo = scan.repository(url)
        meta = {**META, "full_name": repo.lower()}
        replies = [json.dumps(meta), COMMIT.encode(), b'{"license":{"spdx_id":"MIT"}}', data]
        with patch.dict(os.environ, env), patch.object(scan, "fetch", side_effect=replies) as fetch:
            status = scan.main(binary, self.folder / "result")
        urls = [call.args[0] for call in fetch.call_args_list]
        self.assertTrue(urls[1].endswith("/commits/release%2Fcurrent"))
        self.assertTrue(urls[2].endswith("/license?ref=" + COMMIT))
        self.assertEqual(urls[3], f"https://codeload.github.com/{repo}/tar.gz/{COMMIT}")
        self.assertEqual((self.folder / "output").read_text(), "report_ready=true\n")
        return status, version

    def test_air_defaults_match_the_self_scan(self):
        extra = [("demo/examples/broken.py", b"def broken("), ("demo/tmp/broken.py", b"def broken(")]
        status, _ = self.run_fixture(b"value = 42", "  ", extra, url="https://github.com/Shib1000/AirForCode.git/")
        self.assertEqual(status, 0)
        report = json.loads((self.folder / "result/report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], ["examples", "tmp"])
        self.assertEqual([f["path"] for f in report["files"]], ["main.py"])
        self.assertIn("Excluded paths · `examples`, `tmp`", (self.folder / "summary").read_text())

    def test_custom_list_replaces_air_defaults(self):
        self.run_fixture(b"value = 42", "docs/samples", url=AIR_URL)
        report = json.loads((self.folder / "result/report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], ["docs/samples"])

    def test_air_defaults_can_be_disabled(self):
        self.run_fixture(b"value = 42", url=AIR_URL, use_air_defaults="false")
        report = json.loads((self.folder / "result/report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], [])

    def test_air_defaults_do_not_apply_to_another_owner(self):
        self.run_fixture(b"value = 42", url="https://github.com/example/airforcode")
        report = json.loads((self.folder / "result/report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], [])

    def test_exclude_folders_filters_the_scan_and_records_the_exact_scope(self):
        extra = [("demo/examples/broken.py", b"def broken("),
                 ("demo/pkg/sample files/bad.py", b"def broken("),
                 ("demo/other/sample files/ok.py", b"key = 1")]
        status, _ = self.run_fixture(b"value = 42", "examples/, pkg/sample files", extra)
        self.assertEqual(status, 0)
        result = self.folder / "result"
        report = json.loads((result / "report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], ["examples", "pkg/sample files"])
        self.assertEqual({f["path"] for f in report["files"]}, {"main.py", "other/sample files/ok.py"})
        self.assertIn("Excluding examples, pkg/sample files", report["project"])
        self.assertIn("pkg/sample files", (self.folder / "summary").read_text(encoding="utf-8"))
        html = (result / "report.html").read_text(encoding="utf-8")
        self.assertEqual(json.loads(html.split('id="report">')[1].split("</script>")[0]), report)

    def test_scan_matches_html_and_json_with_both_commits(self):
        status, version = self.run_fixture(b"def total(x): return x\nraise Exception('do not run me')\n")
        self.assertEqual(status, 0)
        result = self.folder / "result"
        self.assertEqual(sorted(p.name for p in result.iterdir()), ["report.html", "report.json"])
        report = json.loads((result / "report.json").read_bytes())
        self.assertEqual(report["scope"]["exclude"], [])
        self.assertEqual(report["scanner"]["version"], version)
        self.assertEqual(report["scanner"]["commit"], "b" * 40)
        self.assertEqual(report["source"]["commit"], COMMIT)
        self.assertEqual(report["source"]["license"], "MIT")
        html = (result / "report.html").read_text(encoding="utf-8")
        payload = html.split('id="report">')[1].split("</script>")[0]
        self.assertEqual(json.loads(payload), report)
        self.assertIn("AI readiness", (self.folder / "summary").read_text())

    def test_incomplete_scan_has_diagnostics_without_a_score_summary(self):
        status, _ = self.run_fixture(b"def broken(\n")
        self.assertEqual(status, 2)
        summary = (self.folder / "summary").read_text()
        self.assertIn("Inconclusive", summary)
        self.assertNotIn("AI readiness", summary)
