"""Exercise the real scanner on a fixture with deterministic adapter responses."""
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tests.phase_benchmark import repair


class RepairTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        folder = Path(tmp.name)
        root = folder / 'fixture'
        root.mkdir()
        self.source = root / 'limits.py'
        self.source.write_text('def fits(x): return x <= 2\n')
        (root / 'test_limits.py').write_text('from limits import fits\ndef test_exact(): assert fits(2)\n')
        for cmd in [['init', '-q'], ['add', '.'], ['commit', '-qm', 'original']]:
            subprocess.run(['git', '-c', 'user.name=AIR', '-c', 'user.email=test@example.invalid',
                            '-c', 'core.hooksPath=.disabled', '-c', 'commit.gpgsign=false', *cmd],
                           cwd=root, check=True)
        self.source.write_text('def fits(x): return x < 2\n')
        air = Path(__file__).resolve().parents[1] / 'target/release/airforcode'
        args = SimpleNamespace(checkout=root, air=air, task='Fix fits', base='HEAD', retries=2,
                               test_adapter='runner', agent_adapter='agent',
                               timeout=15, exclude=[], context_budget=1024)
        self.workflow = repair.Workflow(args, folder)
        self.edits = 0

    def simulate(self, mode):
        def send(command, data, timeout):
            if command == 'runner':
                status = 'passed' if '<=' in self.source.read_text() else 'failed'
                tests = [dict(id=k, status=status) for k in data['tests']]
                if mode == 'pending':
                    tests = []
                return dict(snapshot='old' if mode == 'stale' else data['snapshot'], tests=tests)
            self.assertIn('boundary', data['context'])
            self.assertIn('test_limits.py::test_exact', data['failures'])
            self.edits += 1
            if mode == 'stop':
                return dict(decision='unresolved', reason='Need fixture')
            if mode == 'fix':
                self.source.write_text('def fits(x): return x <= 2\n')
            if mode == 'retry':
                self.source.write_text(f'def fits(x): return x < {2-self.edits}\n')
            return dict(decision='edited')
        with patch.object(repair, 'exchange', side_effect=send):
            return self.workflow.run()

    def test_exact_revert_requires_another_run(self):
        out = self.simulate('fix')
        self.assertEqual(out['status'], 'resolved')
        self.assertEqual([t['status'] for t in out['attempts']], ['failed', 'passed'])
        self.assertEqual(self.edits, 1)

    def test_no_edit_stops(self):
        self.assertEqual(self.simulate('unchanged')['reason'], 'No new production edit.')
        self.assertEqual(self.edits, 1)

    def test_explicit_blocker(self):
        self.assertEqual(self.simulate('stop')['reason'], 'Need fixture')

    def test_retries_bounded(self):
        out = self.simulate('retry')
        self.assertEqual(len(out['attempts']), 3)
        self.assertEqual(self.edits, 2)
        self.assertEqual(out['status'], 'unresolved')

    def test_pending_never_passes(self):
        self.assertEqual(self.simulate('pending')['status'], 'unresolved')
        self.assertEqual(self.edits, 0)

    def test_stale_results_rejected(self):
        with self.assertRaisesRegex(ValueError, 'different review snapshot'):
            self.simulate('stale')
