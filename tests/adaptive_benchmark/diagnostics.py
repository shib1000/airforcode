"""Measure file retrieval and review frozen public patches without model or target execution."""
from collections import Counter
import csv
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'phase_benchmark/analysis'))
from localization import DATA, source, read, save, copy
from fixtures import digest


def scan(binary, root, *args):
    proc = subprocess.run([binary, root, *args, '--json', '-'], capture_output=True, text=True)
    if proc.returncode not in (0, 1):
        raise RuntimeError(proc.stderr[:400])
    report = json.loads(proc.stdout)
    assert not report['issues']
    return report


def attach_history(root, history, name, task, files):
    repo = (history / (name + '.git')).resolve()
    base = task['base']
    def git(*args):
        return subprocess.check_output(['git', '-c', 'core.hooksPath=/dev/null',
            '-c', 'core.fsmonitor=false', '--no-replace-objects', *args], cwd=root)
    git('init', '-q')
    (root / '.git/objects/info/alternates').write_text(str(repo / 'objects') + '\n')
    git('read-tree', base)
    git('update-ref', 'HEAD', base)
    opts = ['--language', 'python', '--history', '--diff', base]
    for path in git('ls-tree', '--name-only', '-rz', base).decode().split('\0'):
        if path.endswith('.py') and path not in files:
            assert not set('*[]?').intersection(path)
            opts.extend(['--exclude', path])
    return opts


def rank(paths, refs):
    return next((i for i, p in enumerate(paths, 1) if p in refs), None)


def retrieval(root, binary, previous, name, refs, task, opts):
    now = scan(binary, root, '--pre-edit', task['issue'], '--graph', '--patterns')
    prior = scan(previous, root, '--task', task['issue'])
    fixed = scan(binary, root, '--task', task['issue'], '--context-budget', '2048')
    base = scan(binary, root, *opts)['review']
    assert not base['changes']
    methods = {}
    for key, report in [('current', now), ('prior', prior), ('fixed', fixed)]:
        g = report['guidance']
        paths = list(dict.fromkeys(t['path'] for t in g['targets']))
        methods[key] = dict(rank=rank(paths, refs), first=paths[0] if paths else None,
                            bytes=len(g['text'].encode()), budget=g['budgetBytes'],
                            shown=any(p+':' in g['text'] for p in refs))
    guides = read(DATA / 'guides.json')[name]['notes']
    for key in ('size', 'history', 'air'):
        paths = [line.split()[0] for line in guides[key].splitlines()[1:]]
        methods['original_' + key] = dict(rank=rank(paths, refs), first=paths[0])
    hot = [s['path'] for s in base['correctionHistory'] if s['path'].startswith(task['package'])]
    methods['corrections'] = dict(rank=rank(hot, refs), first=hot[0] if hot else None)
    repo = now['repository']
    graph = repo['graph']
    assert all(n['id'] == i for i, n in enumerate(graph['nodes']))
    assert all(0 <= e[k] < len(graph['nodes']) for e in graph['edges'] for k in ('from', 'to'))
    return dict(reference=refs, methods=methods, commits=base['historyCommits'],
                nodes=Counter(n['kind'] for n in graph['nodes']),
                edges=Counter(e['kind'] for e in graph['edges']),
                helpers=len(repo['patterns']['sharedFunctions']))


def review(root, binary, files, opts, record, row, saved):
    for edit in record:
        path = edit['path']
        assert digest(files[path]) == edit['original_sha256']
        lines = files[path].decode().splitlines(True)
        for change in reversed(edit['changes']):
            start = change['start']
            lines[start:start+change['delete']] = [change['insert']]
        data = ''.join(lines).encode()
        assert digest(data) == edit['patched_sha256']
        (root / path).write_bytes(data)
    try:
        args = [*opts, '--post-edit']
        plan = scan(binary, root, *args)['review']
        assert {c['path'] for c in plan['changes']} == {e['path'] for e in record}
        assert saved['project'] == row['project'] and saved['arm'] == row['arm']
        tests = [dict(id=k, status='passed' if v == 'pass' else 'failed', previous='passed')
                 for k, v in saved['observations'].items() if k in plan['tests']]
        path = root / 'observed.json'
        save(path, dict(snapshot=plan['snapshot'], tests=tests))
        report = scan(binary, root, *args, '--test-results', path)
        r = report['review']
        assert r['snapshot'] == plan['snapshot']
        return dict(project=row['project'], arm=row['arm'], changed=bool(record),
                    solved=bool(int(row['solved'])), regressions=int(row['regressions'] or 0),
                    status=r['status'], old_status=saved['status'], imported=len(tests),
                    tests_added=sorted(set(plan['tests']) - set(saved['checks'])),
                    tests_removed=sorted(set(saved['checks']) - set(plan['tests'])),
                    signals=sorted({s['kind'] for c in r['changes'] for s in c['behaviorChanges']}),
                    api=[a['reasons'] for c in r['changes'] for a in c['apiChanges']],
                    context_bytes=len(report['guidance']['text'].encode()))
    finally:
        for edit in record:
            (root / edit['path']).write_bytes(files[edit['path']])


def main(binary, previous, history, output):
    assert digest(previous.read_bytes()) == read(DATA.parent / 'phase-review/frozen.json')['air']
    rows = list(csv.DictReader((DATA / 'review/attempts.csv').open()))
    edits = read(DATA / 'review/edits.json')
    saved = read(DATA / 'verification.json')
    results, reviews = {}, {}
    for name, task in read(DATA / 'tasks.json').items():
        files, refs = source(history, name, task)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            copy(root, files)
            opts = attach_history(root, history, name, task, files)
            results[name] = retrieval(root, binary, previous, name, refs, task, opts)
            for row in rows:
                if row['project'] == name:
                    i = row['seq']
                    reviews[i] = review(root, binary, files, opts, edits[i], row, saved[i]['final'])
            print(name, {k: m['rank'] for k, m in results[name]['methods'].items()}, flush=True)
    assert len(reviews) == len(rows) == 20
    save(output, dict(current=digest(binary.read_bytes()), prior=digest(previous.read_bytes()),
                      retrieval=results, saved_reviews=reviews))
    print(Counter((r['status'], r['solved']) for r in reviews.values()))


if __name__ == '__main__':
    main(*map(Path, sys.argv[1:]))
