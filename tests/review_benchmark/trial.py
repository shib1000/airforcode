"""Explicitly freeze inputs, or run an authorized round in a fresh workspace."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

from fixtures import CASES, ROOT, copy, digest, fingerprint, read, save, snapshot

HERE=Path(__file__).resolve().parent
MODEL='gpt-6-luna'
ARMS=('unaided','current','feedback','previous')
SCHEDULE=[(p,ARMS[(i+j)%4]) for i in range(4) for j,p in enumerate(CASES)]


def materials(name,arm):
    inputs=read(ROOT/'inputs'/(name+'.json'))
    _,files=snapshot(name)
    assert fingerprint(files)==inputs['broken']
    files['failure.json']=(json.dumps(inputs['evidence'],indent=2)+'\n').encode()
    prompt=(HERE/'prompt.txt').read_text().format(issue=inputs['issue'],guidance=inputs['notes'][arm])
    return files,prompt


def freeze():
    hashes={f.name:digest(f.read_bytes()) for f in HERE.iterdir() if f.suffix in ('.py','.json','.txt','.md') and f.name!='README.md'}
    for binary in ['current','previous']:
        hashes[binary]=digest((ROOT/'bin'/binary).read_bytes())
    manifest=[]
    for seq,(name,arm) in enumerate(SCHEDULE,1):
        files,prompt=materials(name,arm)
        manifest.append(dict(seq=seq,project=name,arm=arm,snapshot=fingerprint(files),
            evidence=digest(files['failure.json']),prompt=digest(prompt.encode())))
    for name in CASES:
        assert len({(r['snapshot'],r['evidence']) for r in manifest if r['project']==name})==1
    path=ROOT/'frozen.json'
    plan=dict(files=hashes,schedule=manifest)
    if path.exists():
        assert read(path)==plan
    else:
        save(path,plan)
    return manifest


def generate(folder,prompt,dest):
    cmd=['codex','exec','--ephemeral','--no-subagents','--ignore-user-config','--skip-git-repo-check',
         '--sandbox','read-only','--model',MODEL,'-c','model_reasoning_effort="low"',
         '-c','web_search="disabled"','-c','approval_policy="never"','--disable','apps',
         '--disable','browser_use','--disable','computer_use','--json','--output-schema',str(HERE/'schema.json'),'-']
    start=time.monotonic()
    timeout=False
    with (dest/'events.jsonl').open('wb') as out,(dest/'log').open('wb') as log:
        process=subprocess.Popen(cmd,cwd=folder,stdin=subprocess.PIPE,stdout=out,stderr=log,start_new_session=True)
        try:
            process.communicate(prompt.encode(),timeout=120)
        except subprocess.TimeoutExpired:
            timeout=True
            os.killpg(process.pid,signal.SIGKILL)
            process.wait()
    return timeout,round(time.monotonic()-start,3)


def attempt(row):
    files,prompt=materials(row['project'],row['arm'])
    assert digest(prompt.encode())==row['prompt'] and fingerprint(files)==row['snapshot']
    dest=ROOT/'runs'/('%02d'%row['seq'])
    dest.mkdir(parents=True,exist_ok=False)
    with tempfile.TemporaryDirectory(prefix='review-',dir='/private/tmp') as d:
        copy(Path(d),files)
        timeout,seconds=generate(Path(d),prompt,dest)
    events=[json.loads(line) for line in (dest/'events.jsonl').read_text().splitlines()]
    items=[e['item'] for e in events if e['type']=='item.completed']
    calls=sum(it['type']=='command_execution' for it in items)
    completed=[e['usage'] for e in events if e['type']=='turn.completed']
    answers=[it['text'] for it in items if it['type']=='agent_message']
    answer=answers[-1] if answers else ''
    try:
        response=json.loads(answer)
    except ValueError:
        response=None
    data=dict(**row,model=MODEL,seconds=seconds,timeout=timeout,completed=bool(completed),
        commands=calls,usage=completed[-1] if completed else {},answer_sha256=digest(answer.encode()),response=response)
    save(dest/'attempt.json',data)
    print(row['seq'],row['project'],row['arm'],bool(completed),seconds,calls,flush=True)
    if not completed and not timeout:
        raise SystemExit('Service failure. Check the private log.')


if __name__=='__main__':
    if sys.argv[1:]==['--freeze']:
        freeze()
    elif sys.argv[1:]==['--run']:
        assert (ROOT/'frozen.json').is_file()
        for row in freeze():
            attempt(row)
    else:
        raise SystemExit('Use --freeze first. Only --run starts paid model sessions.')
