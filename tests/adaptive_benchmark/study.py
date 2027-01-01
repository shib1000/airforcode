"""Repeat the frozen phase protocol with adaptive AIR. Only --run starts model sessions."""
from pathlib import Path
import subprocess
import sys
from unittest.mock import patch

from packets import HERE, render

import run as phase
from analysis import grade


def guidance(name, files, entry):
    try:
        return render(phase.AIR, name, files, entry)[0]
    except RuntimeError:
        # Preserve the original runner's handling of syntactically invalid drafts.
        if entry is None:
            return "Incomplete scan. Check proposed source syntax."
        raise


def freeze(python):
    plan = phase.plan(python)
    for path in [HERE/'study.py', HERE/'packets.py', HERE/'protocol.md',
                 phase.HERE/'analysis/grade.py']:
        plan['inputs'][str(path.relative_to(HERE.parent))] = phase.f.digest(path.read_bytes())
    return plan


def main(action, python):
    if action in ('--grade', '--replay'):
        grade.main(action, python)
        return
    if action not in ('--freeze', '--run'):
        raise SystemExit('Use --freeze, --run, --grade or --replay')
    subprocess.run([sys.executable, '-B', str(phase.SUITE/'isolate.py'), python], check=True)
    path = phase.ROOT/'frozen.json'
    frozen = freeze(python)
    if action == '--freeze':
        assert not path.exists()
        phase.f.save(path, frozen)
        print('Frozen paired inputs, current scanner and protocol.', flush=True)
    else:
        assert frozen == phase.f.read(path)
        for i in range(1, 21):
            phase.attempt(i, python, frozen)


if __name__ == '__main__':
    # Substitute only the renderer, leaving the earlier frozen files intact.
    with patch.object(phase, 'review', guidance):
        main(*sys.argv[1:])
