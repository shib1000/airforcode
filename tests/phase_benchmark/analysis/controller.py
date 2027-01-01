"""Replay known edits through the controller using trusted local adapters, no model."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from run import f, AIR, HERE, SUITE, ROOT, apply, public

SCRIPT = HERE.parents[1]/'scripts/repair.py'


def adapt(role, python, name, ids):
    request = json.load(sys.stdin)
    checkout = Path(request['checkout'])
    base, broken = f.snapshot(name)
    current = {p:(checkout/p).read_bytes() for p in broken}
    if role == 'runner':
        entry = public(name, current, python)
        assert entry and entry['id'] in request['tests']
        return dict(snapshot=request['snapshot'], tests=[entry])
    assert role == 'editor' and f.test_id(name) in request['failures']
    assert 'Static candidates' in request['context']
    records = f.read(ROOT/'results/turns.json')
    expected = broken
    for i in ids:
        row = records[int(i)-1]
        state, revised = apply(row, expected)
        assert row['project'] == name and state == 'applied'
        if current == expected:
            for p in current:
                if current[p] != revised[p]:
                    assert p in base and p != f.TEST
                    (checkout/p).write_bytes(revised[p])
            return dict(decision='edited')
        expected = revised
    raise AssertionError('No corresponding saved repair')


def exercise(python, name, ids):
    base, broken = f.snapshot(name)
    with tempfile.TemporaryDirectory() as d:
        folder = Path(d)
        work = folder/'checkout'
        work.mkdir()
        f.repository(work, base)
        for p in base:
            if base[p] != broken[p]:
                (work/p).write_bytes(broken[p])
        cmd = [sys.executable, '-I', '-B', str(SCRIPT), str(work), '--air', str(AIR),
               '--task', f.CASES[name].issue, '--retries', str(len(ids))]
        for role, flag in [('runner','--test-adapter'),('editor','--agent-adapter')]:
            adapter = folder/role
            args = [sys.executable,'-I','-B',str(Path(__file__).resolve()),role,python,name,*map(str,ids)]
            import shlex
            adapter.write_text('#!/bin/sh\nexec '+shlex.join(args)+'\n')
            os.chmod(adapter, 0o700)
            cmd.extend([flag, str(adapter)])
        proc = subprocess.run(cmd,capture_output=True,text=True,check=True)
        data = json.loads(proc.stdout)
        assert data['status']=='resolved' and len(data['attempts'])==len(ids)+1
        assert len(set(a['snapshot'] for a in data['attempts']))==len(ids)+1
        final = {p:(work/p).read_bytes() for p in base}
        assert all(v['passed'] for v in f.evaluate(name,final,python,True).values())
        return dict(project=name,edits=ids,observations=[r['status'] for r in data['attempts']],
                    status=data['status'],hidden_passes=7)


if __name__=='__main__':
    if sys.argv[1] in ('runner','editor'):
        print(json.dumps(adapt(*sys.argv[1:4], sys.argv[4:])))
    else:
        python=sys.argv[1]
        subprocess.run([sys.executable,'-B',str(SUITE/'isolate.py'),python],check=True)
        rows=f.read(ROOT/'results/turns.json')
        cases=[(r['project'],[r['seq']]) for r in rows[:10] if r['arm']=='air']
        cases.append(('python-semver',[5,16]))
        output=[exercise(python,n,ids) for n,ids in cases]
        f.save(ROOT/'controller.json',output)
        print(output)
