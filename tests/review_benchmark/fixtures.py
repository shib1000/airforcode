"""Prepare fixed package snapshots. Only the isolated runner executes target code."""
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
from cases import CASES
from isolate import run_case

ROOT = Path.cwd()
TEST = 'tests/test_review.py'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fingerprint(files):
    return digest(json.dumps({p: digest(v) for p,v in files.items()},sort_keys=True).encode())


def save(path, data):
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(json.dumps(data,indent=2,sort_keys=True)+'\n')


def read(path):
    return json.loads(path.read_text())


def copy(folder, files):
    for path,data in files.items():
        dest=folder/path
        dest.parent.mkdir(exist_ok=True,parents=True)
        with dest.open('xb') as out:
            out.write(data)


def snapshot(name):
    case=CASES[name]
    def git(*args):
        return subprocess.check_output(['git','--no-replace-objects','--git-dir',
            str(ROOT/'history'/(name+'.git')),*args])
    files={}
    for row in git('ls-tree','-rz',case.commit,'--',case.package).split(b'\0'):
        if not row:
            continue
        header,raw=row.split(b'\t',1)
        path=raw.decode()
        mode,kind,oid=header.decode().split()
        if mode not in ['100644','100755'] or kind!='blob' or not path.endswith('.py'):
            continue
        parts=path.lower().split('/')
        assert path.startswith(case.package+'/') and not set(parts)&{'','..','.','.git'} and '\\' not in path
        if not set(parts)&{'test','tests','example','examples','fixtures','benchmarks','docs'}:
            files[path]=git('cat-file','blob',oid)
    if name=='humanize':
        # Upstream generates this metadata module during a build.
        files['src/humanize/_version.py']=b'__version__ = "0+benchmark"\n'
    test,expr,expected=case.public
    assertion=f'assert {expr} == {expected!r}'
    text=f'{case.setup}\n\ndef test_{test}():\n    {assertion}\n'
    files[TEST]=text.encode()
    target=case.package+'/'+case.module
    assert files[target].count(case.original.encode())==1
    broken=dict(files)
    broken[target]=files[target].replace(case.original.encode(),case.broken.encode())
    return files,broken


def evaluate(name,files,python,hidden=False):
    case=CASES[name]
    checks=case.hidden if hidden else (case.public,)
    # The expressions and imports are the fixed study code in cases.py.
    program='import json\n'+case.setup+'\nCHECKS='+repr(checks)+'''
results={}
for label, expression, expected in CHECKS:
    try:
        actual=eval(expression)
        json.dumps(actual)
    except Exception as error:
        actual={'raises':type(error).__name__}
    results[label]={'expected':expected, 'actual':actual, 'passed':type(actual)==type(expected) and actual==expected}
print(json.dumps(results))
'''
    with tempfile.TemporaryDirectory() as d:
        root=Path(d)
        copy(root,{p:v for p,v in files.items() if p!=TEST})
        proc=run_case(python,root/Path(case.package).parent,program)
        if proc.returncode:
            raise RuntimeError(proc.stderr[-500:])
        result=json.loads(proc.stdout)
        assert set(result)=={item[0] for item in checks}
        return result


def test_id(name):
    return TEST+'::test_'+CASES[name].public[0]


def observation(name,files,outcome):
    check=outcome[CASES[name].public[0]]
    entry=dict(id=test_id(name),previous='passed',status='passed' if check['passed'] else 'failed')
    if not check['passed']:
        lines=files[TEST].decode().splitlines()
        entry['failure']=dict(line=len(lines),assertion=lines[-1].strip(),
            expected=repr(check['expected']), actual=repr(check['actual']))
    return entry


def repository(root,files):
    def git(*args):
        subprocess.run(['git','-c','core.hooksPath=/dev/null','-c','core.fsmonitor=false',
            '-c','commit.gpgsign=false','-c','user.name=Review benchmark',
            '-c','user.email=benchmark@example.invalid',*args],cwd=root,check=True)
    copy(root,files)
    git('init','-q')
    git('add','-f','.')
    git('commit','-qm','Fixture parent','--date=2026-01-01T00:00:00Z')


def scan(root,binary,record=None,prior=False,reason=None):
    opts=[str(ROOT/'bin'/binary),str(root),'--agent','--json',str(root/'report.json')]
    if record is not None:
        save(root/'outcomes.json',record)
        opts+=['--test-results',str(root/'outcomes.json')]
    if prior:
        opts+=['--resolve',str(root/'failed.json')]
    if reason:
        opts+=['--unresolved',reason]
    p=subprocess.run(opts,capture_output=True,text=True)
    if p.returncode not in (0,1):
        raise RuntimeError(p.stderr[:300])
    return read(root/'report.json'),p.stdout.strip(),p.returncode


def assess(name,broken,entry,revision=None,new_entry=None,reason=None):
    base,_=snapshot(name)
    with tempfile.TemporaryDirectory() as d:
        root=Path(d)
        repository(root,base)
        for path,text in broken.items():
            if base[path]!=text:
                (root/path).write_bytes(text)
        plan,_,_=scan(root,'current')
        assert set(plan['review']['tests'])=={entry['id']},plan['review']['tests']
        obs=dict(snapshot=plan['review']['snapshot'],tests=[entry])
        failed,brief,code=scan(root,'current',obs)
        assert code==1 and failed['review']['resolution']['status']=='required'
        if revision is None:
            old={k:v for k,v in entry.items() if k!='failure'}
            _,verbose,_=scan(root,'previous',dict(snapshot=obs['snapshot'],tests=[old]))
            return {'unaided':'', 'feedback':json.dumps(entry,ensure_ascii=False),
                    'previous':verbose, 'current':brief}
        save(root/'failed.json',failed)
        for path,text in revision.items():
            if text!=broken[path]:
                (root/path).write_bytes(text)
        plan,_,_=scan(root,'current',prior=True)
        tests=[new_entry] if new_entry and new_entry['id'] in plan['review']['tests'] else []
        fresh=dict(snapshot=plan['review']['snapshot'],tests=tests)
        r,_,code=scan(root,'current',fresh,True,reason)
        result=r['review']['resolution']
        assert (code==0)==(result['status']=='resolved')
        return result


def prepare(python):
    for name,c in CASES.items():
        base,broken=snapshot(name)
        controls={}
        for key,tree in [('original',base),('broken',broken)]:
            public=evaluate(name,tree,python)
            hidden=evaluate(name,tree,python,True)
            controls[key]=dict(public=public,hidden=hidden)
            assert public[c.public[0]]['passed']==(key=='original'),public
            for label,result in hidden.items():
                assert result['passed']==(key=='original' or label.startswith('retain/')),(name,key,label,result)
        entry=observation(name,broken,controls['broken']['public'])
        notes=assess(name,broken,entry)
        assert 'UNRESOLVED' in notes['current'] and 'expected' in notes['current']
        assert 'UNRESOLVED' not in notes['previous']
        save(ROOT/'inputs'/(name+'.json'),dict(repo=c.repo,commit=c.commit,issue=c.issue,
             target=c.package+'/'+c.module,original=fingerprint(base),broken=fingerprint(broken),
             evidence=entry,controls=controls,notes=notes))
        print(name,c.commit[:10],len(notes['previous']),len(notes['current']),flush=True)


if __name__=='__main__':
    import sys
    prepare(sys.argv[1])
