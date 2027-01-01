"""A new trial using the matched suite. Only --run starts paid sessions."""
import ast
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
SUITE = HERE.parent / "review_benchmark"
sys.path.insert(0, str(SUITE))
import fixtures as f
from trial import generate, MODEL
from score import apply

ROOT = Path.cwd()
AIR = ROOT / "bin/current"
ARMS = ("feedback", "air")
FIRST = [(name, ARMS[(i+j) % 2]) for i, name in enumerate(f.CASES) for j in range(2)]
ORDER = FIRST + list(reversed(FIRST))
REFERENCE = HERE.parents[1] / "docs/experiments/matched-review/inputs"


def excerpt(name, files):
    c = f.CASES[name]
    path = c.package + "/" + c.module
    _, broken = f.snapshot(name)
    initial = broken[path].decode()
    line = initial[:initial.index(c.broken)].count("\n") + 1
    original = [n for n in ast.walk(ast.parse(initial)) if isinstance(n, ast.FunctionDef)
                and n.lineno <= line <= n.end_lineno]
    symbol = min(original, key=lambda n: n.end_lineno - n.lineno).name
    text = files[path].decode()
    try:
        nodes = [n for n in ast.walk(ast.parse(text)) if isinstance(n, ast.FunctionDef) and n.name == symbol]
    except SyntaxError:
        nodes = []
    start, end = max(0, line - 12), line + 12
    if nodes:
        node = min(nodes, key=lambda n: abs(n.lineno - line))
        start, end = node.lineno - 1, node.end_lineno
    return path, "\n".join(text.splitlines()[start:end])


def review(name, files, entry):
    # A private scratch repo, never exposed to the agent.
    base, broken = f.snapshot(name)
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        f.repository(root, base)
        for p, content in broken.items():
            if base[p] != content:
                (root/p).write_bytes(content)
        plan, _, _ = f.scan(root, 'current')
        initial = f.read(REFERENCE / (name+'.json'))['evidence']
        original = dict(snapshot=plan['review']['snapshot'], tests=[initial])
        failed, _, _ = f.scan(root, 'current', original)
        f.save(root/'failed.json',failed)
        for p, content in files.items():
            if content != broken[p]:
                (root/p).write_bytes(content)
        opts = [str(AIR), str(root), '--agent', '--task', f.CASES[name].issue,
                '--context-budget', '2048', '--json', str(root/'report.json')]
        if broken != files:
            opts += ['--resolve', str(root/'failed.json')]
        def scan(args):
            out = subprocess.run(opts+args, capture_output=True, text=True)
            if out.returncode not in [0, 1]:
                return None, "Incomplete scan. Check proposed source syntax."
            return f.read(root/'report.json'), out.stdout
        plan, text = scan([])
        if plan is None:
            return text
        observed = [entry] if entry and entry['id'] in plan['review']['tests'] else []
        f.save(root/'result.json',dict(snapshot=plan['review']['snapshot'], tests=observed))
        _, text = scan(['--test-results', str(root/'result.json')])
        return text


def public(name, files, python):
    try:
        return f.observation(name,files,f.evaluate(name,files,python))
    except (ValueError,RuntimeError,subprocess.TimeoutExpired):
        return None


def materials(i, python):
    name, arm = ORDER[i-1]
    _, files = f.snapshot(name)
    stage = "Repair the known failure."
    if i > 10:
        first = FIRST.index((name,arm))+1
        item = f.read(ROOT/'runs'/str(first)/'attempt.json')
        state, files = apply(item, files)
        stage = f"Review the current draft. Previous proposal status {state}. Repair remaining issues."
    entry = public(name,files,python)
    path, text = excerpt(name,files)
    if i <= 10:
        original = f.read(REFERENCE / (name+'.json'))
        assert entry == original['evidence'] and f.fingerprint(files)==original['broken']
        assert f.CASES[name].broken in text
    evidence = json.dumps(entry or {"status":"check execution error"})
    start=time.monotonic()
    extra=review(name,files,entry) if arm=='air' else ''
    prep=round(time.monotonic()-start,3)
    prompt=(HERE/'prompt.txt').read_text().format(issue=f.CASES[name].issue,stage=stage,
        evidence=evidence,path=path,excerpt=text,extra=extra)
    record=dict(seq=i, project=name, arm=arm, snapshot=f.fingerprint(files),
                prompt=f.digest(prompt.encode()), excerpt=f.digest(text.encode()),
                evidence=entry, extra_bytes=len(extra.encode()), model=MODEL)
    return files,prompt,record,prep


def plan(python):
    hashes={str(p.relative_to(HERE.parent)):f.digest(p.read_bytes())
            for folder in [SUITE,HERE] for p in folder.iterdir()
            if p.suffix in ('.py','.md','.json','.txt')}
    rows=[materials(i,python)[2] for i in range(1,11)]
    for a,b in zip(rows[::2],rows[1::2]):
        assert all(a[k]==b[k] for k in ('project','snapshot','excerpt','evidence'))
    return dict(inputs=hashes,air=f.digest(AIR.read_bytes()),draft=rows,order=[list(x) for x in ORDER])


def attempt(i,python,frozen):
    files,prompt,row,prep=materials(i,python)
    if i<=10:
        assert row==frozen['draft'][i-1]
    dest=ROOT/'runs'/str(i)
    dest.mkdir(parents=True,exist_ok=False)
    f.save(dest/'inputs.json',row)
    with tempfile.TemporaryDirectory(prefix="phase-review-",dir="/private/tmp") as d:
        f.copy(Path(d),files)
        timeout,seconds=generate(Path(d),prompt,dest)
    events=[json.loads(l) for l in (dest/'events.jsonl').read_text().splitlines()]
    items=[e['item'] for e in events if e['type']=='item.completed']
    commands=sum(it['type']=='command_execution' for it in items)
    finished=[e['usage'] for e in events if e['type']=='turn.completed']
    answers=[it['text'] for it in items if it['type']=='agent_message']
    answer=answers[-1] if answers else ''
    try:
        response=json.loads(answer)
    except ValueError:
        response=None
    item=dict(**row,prep=prep,seconds=seconds,timeout=timeout,completed=bool(finished),
              usage=finished[-1] if finished else {},response=response,commands=commands,
              response_hash=f.digest(answer.encode()))
    f.save(dest/'attempt.json',item)
    print(i,row['project'],row['arm'],apply(item,files)[0],seconds,commands,flush=True)
    if not finished and not timeout:
        raise RuntimeError('Service failure. Check private logs.')


if __name__ == '__main__':
    action,python=sys.argv[1:]
    subprocess.run([sys.executable,'-B',str(SUITE/'isolate.py'),python],check=True)
    frozen=plan(python)
    if action=='--freeze':
        assert not (ROOT/'frozen.json').exists()
        f.save(ROOT/'frozen.json',frozen)
        print('Frozen 10 identical paired draft inputs, plus second-stage protocol')
    elif action=='--run':
        assert frozen==f.read(ROOT/'frozen.json')
        for seq in range(1,21):
            attempt(seq,python,frozen)
    else:
        raise SystemExit('Use --freeze or --run')
