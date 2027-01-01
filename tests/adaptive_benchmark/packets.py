"""Render the same saved repair inputs with different AIR configurations. No model calls."""
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'phase_benchmark'))
from run import f, REFERENCE, apply

OLD = REFERENCE.parents[1] / 'phase-review'


def render(binary, name, files, entry, mode='adaptive'):
    base, broken = f.snapshot(name)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        f.repository(root, base)
        for p in broken:
            if broken[p] != base[p]:
                (root/p).write_bytes(broken[p])
        args = [binary, root, '--agent', '--json', root/'report.json']

        def scan(extra=()):
            proc = subprocess.run([*args, *extra], text=True, capture_output=True)
            if proc.returncode not in (0, 1):
                raise RuntimeError(proc.stderr[:400])
            return f.read(root / 'report.json'), proc.stdout

        plan, _ = scan()
        initial = f.read(REFERENCE / (name+'.json'))['evidence']
        f.save(root/'observed.json', dict(snapshot=plan['review']['snapshot'], tests=[initial]))
        observed = ['--test-results', root/'observed.json']
        failed, _ = scan(observed)
        assert failed['review']['status'] == 'failed'
        if broken != files:
            f.save(root/'failed.json', failed)
            args.extend(['--resolve', root/'failed.json'])
            for p in files:
                if files[p] != broken[p]:
                    (root/p).write_bytes(files[p])
        args.extend(['--task', f.CASES[name].issue])
        if mode != 'prior':
            args.append('--post-edit')
        if mode != 'adaptive':
            args.extend(['--context-budget', '2048'])
        plan, _ = scan()
        tests = [entry] if entry and entry['id'] in plan['review']['tests'] else []
        f.save(root/'observed.json', dict(snapshot=plan['review']['snapshot'], tests=tests))
        final, text = scan(observed)
        g = final['guidance']
        context = g['text'].encode()
        assert len(context) <= g['budgetBytes'] and text.endswith(g['text'])
        return text, dict(budget=g['budgetBytes'], reason=g.get('budgetReason', 'explicit'),
                          context_bytes=len(context), total_bytes=len(text.encode()),
                          digest=f.digest(text.encode()), status=final['review']['status'])


def compare(current, previous, output):
    assert f.digest(previous.read_bytes()) == f.read(OLD/'frozen.json')['air']
    turns = f.read(OLD/'results/turns.json')
    rows = []
    for turn in turns:
        name, arm = turn['project'], turn['arm']
        _, files = f.snapshot(name)
        stage = 'draft' if turn['seq'] <= 10 else 'review'
        if stage == 'draft' and arm != 'air':
            continue  # The first two arms start from the same source and public result.
        if stage == 'review':
            item = next(t for t in turns[:10] if (t['project'], t['arm']) == (name, arm))
            _, files = apply(item, files)
        assert f.fingerprint(files) == turn['snapshot']
        notes = {}
        for mode in ('prior', 'fixed', 'adaptive'):
            binary = previous if mode == 'prior' else current
            _, info = render(binary, name, files, turn['evidence'], mode)
            notes[mode] = info
        if arm == 'air':
            assert notes['prior']['total_bytes'] == turn['extra_bytes']
        different = notes['adaptive']['digest'] != notes['fixed']['digest']
        rows.append(dict(seq=turn['seq'], project=name, stage=stage, draft_arm=arm if stage == 'review' else None,
                         changed_by_budget=different, packets=notes))
        print(turn['seq'], name, stage, [i['total_bytes'] for i in notes.values()], different, flush=True)
    f.save(output, rows)


if __name__ == '__main__':
    compare(*map(Path, sys.argv[1:]))
