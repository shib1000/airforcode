"""Recompute the benchmark from the recorded outcomes or replay on isolated copies."""
from pathlib import Path
import json,sys,csv
from collections import Counter
sys.path.insert(0,str(Path(sys.argv[1]).resolve()))
from fixtures import *
from score import score,summarize
from trial import HERE,ARMS,materials
folder=ROOT/'report'
plan=read(ROOT/'frozen.json')
rows=list(csv.DictReader((folder/'attempts.csv').open()))
outcomes=read(folder/'checks.json')
responses=read(folder/'proposals.json')
records=[]
sessions=set()
assert len(rows)==len(outcomes)==len(responses)==20
assert all((HERE/f).is_file() and digest((HERE/f).read_bytes())==s for f,s in plan['files'].items() if f not in ['current','previous'])
for n in CASES:
    subset=[r for r in plan['schedule'] if r['project']==n]
    assert {r['arm'] for r in subset}==set(ARMS) and len({r['snapshot'] for r in subset})==1
    assert len({r['evidence'] for r in subset})==1
    assert len([r for r in rows if r['project']==n])==4
    inputs=read(ROOT/'inputs'/(n+'.json'))
    for name,control in inputs['controls'].items():
        for label,test in {**control['hidden'],**control['public']}.items():
            assert test['passed']==(name=='original' or label.startswith('retain/'))
    if len(sys.argv)>2:
        python=sys.argv[2]
        base,broken=snapshot(n)
        for label,files in [('original',base),('broken',broken)]:
            c=inputs['controls'][label]
            assert evaluate(n,files,python)==c['public'] and evaluate(n,files,python,True)==c['hidden']
            obs=observation(n,files,c['public'])
            result=assess(n,broken,inputs['evidence'],files,obs)
            assert result['status']==('resolved' if label=='original' else 'blocked')
        print(n,'original and broken checks, exact revert and unchanged blocker verified',flush=True)
for data,row in zip(plan['schedule'],rows):
    seq=str(data['seq'])
    assert row['seq']==seq and data['arm']==row['arm'] and data['project']==row['project']
    for k in ['seq','solved','visible_pass','hidden_issue_pass','commands','total_tokens','input_tokens','output_tokens','cached_input_tokens','guidance_characters']:
        row[k]=int(row[k])
    row['seconds']=float(row['seconds'])
    row['regressions']=int(row['regressions']) if row['regressions'] else None
    records.append(row)
    check=outcomes[seq]
    assert row['total_tokens']==row['input_tokens']+row['output_tokens']
    assert check['resolution']['status']==row['resolution']
    assert row['solved']==int(row['state']=='applied' and all(test['passed'] for test in {**check['public'],**check['hidden']}.values()))
    assert row['decision']==responses[seq]['decision']
    fields=read(ROOT/'inputs'/(row['project']+'.json'))
    assert row['guidance_characters']==len(fields['notes'][row['arm']])
    assert data['evidence']==digest((json.dumps(fields['evidence'],indent=2)+'\n').encode())
    assert data['prompt']==digest((HERE/'prompt.txt').read_text().format(issue=fields['issue'],guidance=fields['notes'][row['arm']]).encode())
    d=ROOT/'runs'/seq.zfill(2)
    if d.exists():
        item=read(d/'attempt.json')
        assert all(item[k]==v for k,v in data.items())
        events=[json.loads(l) for l in (d/'events.jsonl').read_text().splitlines()]
        session=events[0]['thread_id']
        assert session not in sessions
        sessions.add(session)
        assert [e['usage'] for e in events if e['type']=='turn.completed']==[item['usage']]
        items=[e['item'] for e in events if e['type']=='item.completed']
        text=[it['text'] for it in items if it['type']=='agent_message'][-1]
        assert digest(text.encode())==item['answer_sha256']==row['response_sha256']
        assert json.loads(text)==item['response']==responses[seq]
        assert sum(it['type']=='command_execution' for it in items)==row['commands']
    if len(sys.argv)>2:
        files,prompt=materials(data['project'],data['arm'])
        assert digest(prompt.encode())==data['prompt'] and fingerprint(files)==data['snapshot']
        attempt=dict(**data,completed=True,timeout=False,response=responses[seq],commands=row['commands'],seconds=row['seconds'],
                     usage={k:row[k] for k in ('input_tokens','output_tokens','cached_input_tokens')},answer_sha256=row['response_sha256'])
        new,detail=score(attempt,sys.argv[2])
        assert detail==check and new==row
assert summarize(records)==read(folder/'summary.json')
print('Verified all 20 records and paired comparisons. Private session IDs checked',len(sessions))
