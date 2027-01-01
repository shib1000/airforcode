"""Verify inputs and grade a complete run or replay saved proposals. No model calls."""
import csv
import json
from math import comb
from pathlib import Path
import subprocess
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
import run as trial
from run import f, ROOT, FIRST, ORDER, SUITE, REFERENCE, apply


def collect():
    records = []
    sessions = set()
    for i in range(1,21):
        folder = ROOT / 'runs' / str(i)
        item = f.read(folder / 'attempt.json')
        events = [json.loads(s) for s in (folder/'events.jsonl').read_text().splitlines()]
        session = events[0]['thread_id']
        assert session not in sessions
        sessions.add(session)
        assert [e['usage'] for e in events if e['type'] == 'turn.completed'] == [item['usage']]
        items = [e['item'] for e in events if e['type']=='item.completed']
        answer = [e['text'] for e in items if e['type']=='agent_message'][-1]
        assert f.digest(answer.encode())==item['response_hash']
        assert json.loads(answer)==item['response']
        assert sum(e['type']=='command_execution' for e in items)==item['commands']
        records.append(item)
    return records


def grade(item, records, python):
    i,name,arm=item['seq'],item['project'],item['arm']
    _,broken=f.snapshot(name)
    files=broken
    if i>10:
        draft=records[FIRST.index((name,arm))]
        _,files=apply(draft,broken)
    assert f.fingerprint(files)==item['snapshot']
    assert trial.public(name,files,python)==item['evidence']
    path,text=trial.excerpt(name,files)
    assert f.digest(text.encode())==item['excerpt']
    state,revision=apply(item,files)
    changed=revision!=broken
    try:
        public=f.evaluate(name,revision,python)
        hidden=f.evaluate(name,revision,python,True)
    except (RuntimeError,ValueError,subprocess.TimeoutExpired):
        public=hidden={}
        state='grade_error'
    entry=f.observation(name,revision,public) if public else None
    initial=f.read(REFERENCE/(name+'.json'))['evidence']
    reason=item['response']['reason'] if state=='unresolved' else None
    try:
        gate=f.assess(name,broken,initial,revision,entry,reason)['status']
    except RuntimeError:
        if state!='grade_error':
            raise
        gate='incomplete'
    visible=int(bool(entry and entry['status']=='passed'))
    faults=sum(v['passed'] for k,v in hidden.items() if k.startswith('issue/'))
    losses=sum(not v['passed'] for k,v in hidden.items() if k.startswith('retain/'))
    valid=state=='applied' or (i>10 and state=='accepted')
    solved=int(valid and changed and visible and faults==3 and not losses)
    usage=item['usage']
    row=dict(seq=i,project=name,arm=arm,stage='draft' if i<=10 else 'review',state=state,
             changed=int(changed),solved=solved,public_pass=visible,hidden_issue_pass=faults,
             regressions=losses if changed and hidden else None,gate=gate,
             commands=item['commands'],seconds=item['seconds'],air_prep_seconds=item['prep'],
             tokens=usage['input_tokens']+usage['output_tokens'],extra_bytes=item['extra_bytes'])
    return row,dict(public=public,hidden=hidden,source=f.fingerprint(revision))


def summary(rows):
    groups={}
    for arm in trial.ARMS:
        sub=[r for r in rows if r['arm']==arm]
        initial={r['project']:r['solved'] for r in sub if r['stage']=='draft'}
        final=[r for r in sub if r['stage']=='review']
        groups[arm]=dict(draft=sum(initial.values()),final=sum(r['solved'] for r in final),
             rescued=sum(r['solved'] and not initial[r['project']] for r in final),
             lost=sum(not r['solved'] and initial[r['project']] for r in final),
             regressing_patches=sum(bool(r['regressions']) for r in final),
             tokens=sum(r['tokens'] for r in sub),seconds=round(sum(r['seconds'] for r in sub),3),
             air_prep_seconds=round(sum(r['air_prep_seconds'] for r in sub),3))
    pairs={}
    for stage in ('draft','review'):
        by_task={}
        for r in rows:
            if r['stage']==stage:
                by_task.setdefault(r['project'],{})[r['arm']]=r['solved']
        diff=[out['air']-out['feedback'] for out in by_task.values()]
        w,l=diff.count(1),diff.count(-1)
        p=min(1,2*sum(comb(w+l,i) for i in range(min(w,l)+1))/2**(w+l))
        pairs[stage]=dict(wins=w,losses=l,ties=diff.count(0),two_sided_sign_p=p)
    return dict(groups=groups,air_vs_feedback=pairs)


def controls(python):
    for name in f.CASES:
        original=f.read(REFERENCE/(name+'.json'))
        for tag,source in zip(['original','broken'],f.snapshot(name)):
            assert f.fingerprint(source)==original[tag]
            for field in ['public','hidden']:
                assert f.evaluate(name,source,python,field=='hidden')==original['controls'][tag][field]


def main(mode,python):
    if mode not in ['--grade','--replay']:
        raise ValueError('Select --grade or --replay')
    subprocess.run([sys.executable,'-B',str(SUITE/'isolate.py'),python],check=True)
    frozen=f.read(ROOT/'frozen.json')
    assert frozen['order']==[list(t) for t in ORDER]
    for name,sha in frozen['inputs'].items():
        assert f.digest((SUITE.parent/name).read_bytes())==sha
    controls(python)
    out=ROOT/'results'
    if mode=='--grade':
        assert f.digest(trial.AIR.read_bytes())==frozen['air']
        records=collect()
    else:
        records=f.read(out/'turns.json')
    assert len(records)==20
    rows=[]
    checks={}
    for i,item in enumerate(records,1):
        assert item['seq']==i and (item['project'],item['arm'])==ORDER[i-1]
        if i<=10:
            assert all(item[k]==v for k,v in frozen['draft'][i-1].items())
        if mode=='--grade':
            assert all(item[k]==v for k,v in trial.materials(i,python)[2].items())
        row,detail=grade(item,records,python)
        rows.append(row)
        checks[str(i)]=detail
        print(i,row['project'],row['arm'],row['state'],row['solved'],row['gate'],flush=True)
    totals=summary(rows)
    if mode=='--grade':
        out.mkdir(exist_ok=False)
        f.save(out/'turns.json',records)
        f.save(out/'checks.json',checks)
        f.save(out/'summary.json',totals)
        with (out/'attempts.csv').open('w',newline='') as fd:
            writer=csv.DictWriter(fd,fieldnames=list(rows[0]),lineterminator='\n')
            writer.writeheader()
            writer.writerows(rows)
    else:
        assert checks==f.read(out/'checks.json')
        assert totals==f.read(out/'summary.json')
        with (out/'attempts.csv').open() as fd:
            assert list(csv.DictReader(fd))==[{k:'' if v is None else str(v) for k,v in r.items()} for r in rows]
    print(totals)


if __name__=='__main__':
    main(*sys.argv[1:])
