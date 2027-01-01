# Inspect the experiment

[Projects and issues](tasks.json) lists the full parent and reference hashes. [Guidance](guides.json) contains the exact text supplied to each arm. The history window counts non-merge commits touching the current path in the 180 days ending at the base commit, inclusive. No rename tracking was used. Each agent saw the same base package and existing Python tests. Examples, fixtures, docs, benchmarks, non-Python files, links and Git metadata were excluded.

## Decisions and raw results

| Round | Plan | Prompt | Schema | Order | Attempts | Individual checks | Applied edits |
|---|---|---|---|---|---|---|---|
| Original | [Plan](round1/protocol.md) | [Prompt](round1/prompt.txt) | [Schema](round1/schema.json) | [Order](round1/schedule.json) | [CSV](round1/attempts.csv) | [JSON](round1/checks.json) | [Changes](round1/edits.json) |
| Required edit | [Plan](round2/protocol.md) | [Prompt](round2/prompt.txt) | [Schema](round2/schema.json) | [Order](round2/schedule.json) | [CSV](round2/attempts.csv) | [JSON](round2/checks.json) | [Changes](round2/edits.json) |

The sequence number within each round joins the CSV to individual check outcomes and applied edits. Each change uses a zero-based starting line, number of lines removed and inserted text. Apply changes in descending starting-line order to the pinned UTF-8 file, retaining line endings. Check the SHA-256 before and after. Empty change lists indicate that no candidate was applied. The ledger retains both prompt and final-response hashes. No shell transcripts, user identifiers, working trees, credentials or full source archives are included.

Each Codex process used an ephemeral read-only directory, disabled web search and subagents, and the same model and low reasoning setting. The directory contained the base snapshot. The prompt was filled with the recorded issue and guidance via Python string formatting. The reference revision, test harness, future history, and other attempts were kept out of the working directory. The same tools and limits applied within each round. Each output had to propose at most four edits with at most 5,000 replacement characters combined. Each before string had to match exactly once in a production file. An empty patch, invalid edit or timeout scored zero. No manual repair was allowed.

The reported command count is the number of completed command executions. A single shell call can contain several reads. The 120-second wall time was enforced by the parent process. Command and patch limits were checked at scoring. The raw token count adds model-reported input and output, including cached input once. It measures context volume, not cost. The elapsed time covers CLI startup through exit. Scanning, snapshot assembly and separate test execution are excluded. The comparison does not hold prompt length constant. There was no fixed token ceiling.

## What passed and failed

The [control results](controls.json) were recorded before agent runs. All issue checks had to fail on the parent and pass on the reference. All retention checks had to pass on both. An exception fails its check. Retention regressions are counted only on patches that applied. When no patch applied, running the unchanged baseline verifies that the bug still reproduces. The regression field stays blank in the CSV. Review the [per-arm totals and paired counts](summary.json). A two-sided sign test conditions on the discordant projects and assumes independent fair directions under the null. With no discordant pairs the reported value is 1.

These are study-authored behavioral checks run on CPython 3.12.16 for macOS arm64. Each copy ran in a fresh process using a deny-by-default macOS sandbox with no writes, networking or child processes. The interpreter used isolated mode, no site initialization, no bytecode writes, a five-second CPU limit and ten seconds of wall time per test process. These checks cover only the behaviors below. The original projects' complete suites were outside the pilot.

<details>
<summary>Frozen behavioral checks</summary>

```python
"""Accept an import path, not a source tree with installer code. Stdlib only."""
import json
import sys
from itertools import count, islice
results = {}
def check(group, label, fn):
    try:
        ok=bool(fn())
        status='pass' if ok else 'fail'
    except Exception as e:
        status=type(e).__name__
    results[group+'/'+label]=status

def fix(label,fn): check('issue',label,fn)
def keep(label,fn): check('retain',label,fn)

def packaging():
    from packaging.requirements import Requirement, InvalidRequirement
    def rejects(text):
        try: Requirement(text)
        except InvalidRequirement: return True
        return False
    for i,bad in enumerate(['quasar_','orbit_[x]','lime[foo_]','lime[ok,bad_]','h_z__>=2']):
        fix('underscore-'+str(i),lambda:rejects(bad))
    for i,text in enumerate(['r','9','abc--..__d','foo_bar[z__9,blue-green]>=2','model.a[b.c]']):
        keep('valid-'+str(i),lambda:Requirement(text).name==text.split('[')[0])
    for i,text in enumerate(['_a','abc-','xyz.','a[_b]','a[c-]']):
        keep('invalid-'+str(i),lambda:rejects(text))

def boltons():
    import boltons.dictutils as mapping
    import boltons.urlutils as urls
    for prefix,cls in [('dict',mapping.OrderedMultiDict),('url',urls.OrderedMultiDict),
                       ('params',urls.QueryParamDict)]:
        def consume():
            m=cls()
            m.addlist('key',(a for a in (3,2,3)))
            return m.getlist('key')==[3,2,3] and m.get('key')==3 and list(m.iteritems(multi=True))==[('key',3),('key',2),('key',3)]
        def existing():
            m=cls()
            m.add('k',1)
            m.add('q',0)
            m.addlist('k',iter([2,3]))
            return m['k']==3 and m.getlist('k')==[1,2,3] and list(m.iteritems(multi=True))==[('k',1),('q',0),('k',2),('k',3)]
        def empty():
            m=cls()
            m.addlist('gone',iter([]))
            return len(m)==0 and m.keys()==[] and m.get('gone') is None
        def plain(seq,expect):
            m=cls()
            m.addlist('q',seq)
            return m.getlist('q')==expect and len(m)==bool(expect)
        fix(prefix+'-generator',consume)
        fix(prefix+'-existing',existing)
        fix(prefix+'-empty-iterator',empty)
        keep(prefix+'-list',lambda:plain([1,2,1],[1,2,1]))
        keep(prefix+'-tuple',lambda:plain((1,4),[1,4]))
        keep(prefix+'-empty-list',lambda:plain([],[]))

def toolz():
    from toolz import interpose
    def empty(seq):
        result=interpose('x',seq)
        return iter(result) is result and list(result)==[]
    fix('empty-list',lambda:empty([]))
    fix('empty-iter',lambda:empty(iter(())))
    fix('empty-generator',lambda:empty(n for n in []))
    fix('empty-string',lambda:empty(''))
    keep('singleton',lambda:list(interpose(9,iter([1])))==[1])
    keep('pairs',lambda:list(interpose(None,[False,0,5]))==[False,None,0,None,5])
    keep('text',lambda:''.join(interpose('_','abc'))=='a_b_c')
    keep('unbounded',lambda:list(islice(interpose(-1,count(2)),5))==[2,-1,3,-1,4])
    keep('iterable',lambda:list(interpose('x',(k for k in [1,2])))==[1,'x',2])

def sqlparse():
    import sqlparse
    def item(s):return sqlparse.parse(s)[0].tokens[0]
    fix('real',lambda:item('alpha.beta.gamma').get_real_name()=='gamma')
    fix('four',lambda:item('aa.bb.cc.dd').get_name()=='dd')
    fix('alias-real',lambda:item('aa.bb.cc AS zz').get_real_name()=='cc')
    fix('function',lambda:item('aa.bb.my_calc(2)').get_real_name()=='my_calc')
    fix('quoted',lambda:item('"foo"."bar"."baz"').get_real_name()=='baz')
    keep('alias',lambda:item('aa.bb.cc AS zz').get_alias()=='zz')
    keep('aliased-name',lambda:item('aa.bb.cc AS zz').get_name()=='zz')
    keep('parent',lambda:item('aa.bb.cc.dd').get_parent_name()=='aa')
    keep('two',lambda:item('aa.bb').get_name()=='bb')
    keep('simple',lambda:item('aa').get_real_name()=='aa')
    keep('quoted-two',lambda:item('aa."Blue"').get_real_name()=='Blue')

def markdown():
    import markdown as md
    from markdown.extensions.fenced_code import FencedCodeExtension
    from markdown.extensions.attr_list import AttrListExtension
    def render(attrs,html=False,attr_list=True):
        ext=[FencedCodeExtension()]
        if attr_list:ext.append(AttrListExtension())
        return md.markdown('~~~{.go '+attrs+'}\n1 < 2\n~~~',extensions=ext,output_format='html' if html else 'xhtml')
    def expect(attrs=''):
        return '<pre><code class="language-go"'+attrs+'>1 &lt; 2\n</code></pre>'
    for h in (True,False):
        key='html-' if h else 'xhtml-'
        fix(key+'true',lambda:render('linenums=true',h)==expect(' linenums="linenums"'))
        fix(key+'false',lambda:render('linenums=false',h)==expect())
        fix(key+'mix',lambda:render('guess_lang=false linenums=true title="Tea & cake"',h)==expect(' linenums="linenums" title="Tea &amp; cake"'))
        fix(key+'strings',lambda:render('hidden=true linenums=true',h)==expect(' hidden="true" linenums="linenums"'))
        keep(key+'flag',lambda:render('data-mode',h)==expect(' data-mode="data-mode"'))
        keep(key+'no-list',lambda:render('title="abc"',h,False)==expect())
        keep(key+'escape',lambda:render('title="Tea & cake"',h)==expect(' title="Tea &amp; cake"'))
        keep(key+'engine',lambda:render('use_pygments=false',h)==expect())
        keep(key+'off',lambda:render('use_pygments=true',h)==expect())

if __name__=='__main__':
    {'packaging':packaging,'boltons':boltons,'toolz':toolz,'sqlparse':sqlparse,'markdown':markdown}[PROJECT]()
    print(json.dumps(results,sort_keys=True))

```
</details>
