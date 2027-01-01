"""Score every review against isolated checks. Never start a model here."""
import csv
from math import comb
import subprocess
import sys
from fixtures import CASES, ROOT, TEST, assess, evaluate, observation, read, save, snapshot
from trial import ARMS


def apply(item, broken):
    response=item['response']
    if item['timeout']:
        return 'timeout',broken
    if not item['completed'] or not response:
        return 'invalid',broken
    edits=response['edits']
    decision=response['decision']
    if item['commands']>12 or len(edits)>4 or sum(len(e['after']) for e in edits)>5000:
        return 'over_budget',broken
    if decision=='unresolved':
        reason=response['reason'].strip()
        if not edits and 0<len(reason)<=500 and reason.isprintable():
            return 'unresolved',broken
        return 'invalid',broken
    if decision=='accept' and not edits:
        return 'accepted',broken
    if decision!='repair' or not edits:
        return 'invalid',broken
    files=dict(broken)
    for e in edits:
        p=e['path']
        old=e['before'].encode()
        if p not in files or p in [TEST,'src/humanize/_version.py']:
            return 'bad_path',broken
        if not old or files[p].count(old)!=1:
            return 'no_unique_match',broken
        files[p]=files[p].replace(old,e['after'].encode(),1)
    return ('applied',files) if files!=broken else ('no_edit',broken)


def score(item,python):
    name=item['project']
    source=read(ROOT/'inputs'/(name+'.json'))
    _,broken=snapshot(name)
    state,revision=apply(item,broken)
    reason=item['response']['reason'] if state=='unresolved' else None
    try:
        public=evaluate(name,revision,python)
        hidden=evaluate(name,revision,python,True)
    except (RuntimeError,subprocess.TimeoutExpired,ValueError):
        if state!='applied':
            raise
        public=hidden={}
        state='grade_error'
    entry=observation(name,revision,public) if public else None
    try:
        resolution=assess(name,broken,source['evidence'],revision,entry,reason)
    except RuntimeError:
        if state!='grade_error':
            raise
        resolution={'status':'incomplete'}
    visible=int(bool(entry and entry['status']=='passed'))
    fixed=sum(v['passed'] for k,v in hidden.items() if k.startswith('issue/'))
    lost=sum(not v['passed'] for k,v in hidden.items() if k.startswith('retain/'))
    solved=int(state=='applied' and visible and fixed==3 and lost==0)
    usage=item['usage']
    tokens=usage.get('input_tokens',0)+usage.get('output_tokens',0)
    row=dict(seq=item['seq'],project=name,arm=item['arm'],decision=(item['response'] or {}).get('decision'),
             state=state,solved=solved,visible_pass=visible,hidden_issue_pass=fixed,
             regressions=lost if state=='applied' else None,resolution=resolution['status'],
             commands=item['commands'],seconds=item['seconds'],input_tokens=usage.get('input_tokens'),
             cached_input_tokens=usage.get('cached_input_tokens'),output_tokens=usage.get('output_tokens'),
             total_tokens=tokens if usage else None,guidance_characters=len(source['notes'][item['arm']]),
             response_sha256=item['answer_sha256'])
    return row,dict(public=public,hidden=hidden,resolution=resolution)


def summarize(rows):
    output={}
    for arm in ARMS:
        sub=[r for r in rows if r['arm']==arm]
        assert len(sub)==len(CASES)
        totals={key:round(sum(r[key] or 0 for r in sub),3) for key in
                ['solved','visible_pass','regressions','seconds','total_tokens','guidance_characters']}
        totals.update(applied=sum(r['state']=='applied' for r in sub),
                      unresolved=sum(r['state']=='unresolved' for r in sub),
                      regressing_patches=sum(bool(r['regressions']) for r in sub))
        output[arm]=totals
    pairs={}
    for arm in ARMS:
        if arm=='current':
            continue
        diffs=[]
        for project in CASES:
            scores={r['arm']:r['solved'] for r in rows if r['project']==project}
            diffs.append(scores['current']-scores[arm])
        wins,losses=diffs.count(1),diffs.count(-1)
        n=wins+losses
        p=min(1,2*sum(comb(n,i) for i in range(min(wins,losses)+1))/(2**n))
        pairs[arm]=dict(wins=wins,losses=losses,ties=diffs.count(0),two_sided_sign_p=p)
    return dict(groups=output,current_vs=pairs)


def grade(python):
    records=[]
    checks={}
    proposals={}
    for plan in read(ROOT/'frozen.json')['schedule']:
        i=plan['seq']
        item=read(ROOT/'runs'/('%02d'%i)/'attempt.json')
        assert all(item[key]==value for key,value in plan.items())
        row,checks[str(i)]=score(item,python)
        records.append(row)
        proposals[str(i)]=item['response']
        print(i,row['arm'],row['project'],row['state'],row['solved'],row['resolution'],flush=True)
    summary=summarize(records)
    folder=ROOT/'report'
    save(folder/'summary.json',summary)
    save(folder/'checks.json',checks)
    save(folder/'proposals.json',proposals)
    with (folder/'attempts.csv').open('w',newline='') as f:
        writer=csv.DictWriter(f,fieldnames=list(records[0]),lineterminator='\n')
        writer.writeheader()
        writer.writerows(records)


if __name__=='__main__':
    subprocess.run([sys.executable,'-B',str(__import__('pathlib').Path(__file__).with_name('isolate.py')),sys.argv[1]],check=True)
    grade(sys.argv[1])
