"""Offline retrieval diagnostic on the five earlier issues. Never execute targets."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parents[1]
DATA = HERE.parents[1] / 'docs/experiments/five-project-repeat'
sys.path.insert(0, str(HERE.parent / 'review_benchmark'))
from fixtures import copy, fingerprint, read, save


def source(history, name, task):
    def git(*args):
        return subprocess.check_output(['git','--no-replace-objects','--git-dir',str(history/(name+'.git')),*args])
    files={}
    for row in git('ls-tree','-rz',task['base']).split(b'\0'):
        if not row:
            continue
        h,p=row.decode().split('\t',1)
        mode,kind,oid=h.split()
        if mode not in ('100644','100755') or kind!='blob' or not p.endswith('.py'):
            continue
        assert not set(p.lower().split('/')) & {'.git','..','.',''} and '\\' not in p
        if not p.startswith((task['package'],'tests/')):
            continue
        if set(p.lower().split('/')) & {'examples','example','fixtures','__fixtures__','benchmarks','docs','testdata'}:
            continue
        files[p]=git('cat-file','blob',oid)
    assert fingerprint(files)==read(DATA/'guides.json')[name]['tree_digest']
    changed=git('diff','--no-ext-diff','--no-textconv','--name-only',task['base'],task['reference'],
                '--',task['package']).decode().splitlines()
    references=[p for p in changed if p in files and 'tests' not in p.split('/')]
    return files,references


def analyze(air,history):
    results={}
    for name,task in read(DATA/'tasks.json').items():
        files,refs=source(history,name,task)
        with tempfile.TemporaryDirectory() as d:
            copy(Path(d),files)
            result=subprocess.check_output([air,d,'--task',task['issue'],'--json','-'])
        guidance=json.loads(result)['guidance']
        targets=guidance['targets']
        paths=[t['path'] for t in targets]
        ranks={p:paths.index(p)+1 if p in paths else None for p in refs}
        results[name]=dict(reference_file_ranks=ranks,first=paths[0] if paths else None,
                           text_shows_reference=any(p+':' in guidance['text'] for p in refs))
    return results


if __name__=='__main__':
    result=analyze(sys.argv[1],Path(sys.argv[2]))
    save(Path(sys.argv[3]),result)
    print(result)
