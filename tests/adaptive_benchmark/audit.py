"""Recompute source outcomes, usage and context differences without any model calls."""
import csv
from math import comb
from pathlib import Path

from packets import OLD, apply, f, render


def compare(left, right):
    assert len(left) == len(right) == 5 and set(left) == set(right)
    wins = sum(left[p] > right[p] for p in left)
    losses = sum(left[p] < right[p] for p in left)
    n = wins + losses
    p = min(1, 2 * sum(comb(n, k) for k in range(min(wins, losses)+1)) / 2**n)
    return dict(wins=wins, losses=losses, ties=5-n, two_sided_sign_p=p)


def detail(row, check, item, draft):
    name = item['project']
    _, original = f.snapshot(name)
    files = original
    if row['stage'] == 'review':
        _, files = apply(draft, original)
    assert item['snapshot'] == f.fingerprint(files)
    state, patched = apply(item, files)
    assert check['source'] == f.fingerprint(patched) and state == row['state']
    failed = [k for k,v in {**check['public'], **check['hidden']}.items() if not v['passed']]
    assert len(check['hidden']) == 7 and len(check['public']) == 1
    correct = int(patched != original and not failed)
    valid = state == 'applied' or (row['stage'] == 'review' and state == 'accepted')
    assert int(row['solved']) == correct * valid
    assert int(row['tokens']) == item['usage']['input_tokens'] + item['usage']['output_tokens']
    out = dict(source_pass=correct, valid=valid, failed=failed)
    if row['arm'] == 'air':
        binary = Path('bin/current')
        for mode in ['adaptive', 'fixed']:
            _, out[mode] = render(binary, name, files, item['evidence'], mode)
        assert item['extra_bytes'] == out['adaptive']['total_bytes']
        out['budget_changed_text'] = out['adaptive']['digest'] != out['fixed']['digest']
    else:
        assert item['extra_bytes'] == 0
    return out


def main():
    root = Path('results')
    plan = f.read(Path('frozen.json'))
    assert plan['air'] == f.digest(Path('bin/current').read_bytes())
    old = f.read(OLD/'frozen.json')
    rows = list(csv.DictReader((root/'attempts.csv').open()))
    records = f.read(root/'turns.json')
    checks = f.read(root/'checks.json')
    totals = f.read(root/'summary.json')
    assert len(rows) == len(records) == len(checks) == 20
    initial = {(r['project'],r['arm']):r for r in records[:10]}
    outcomes = {}
    for i, (row, item) in enumerate(zip(rows, records), 1):
        assert int(row['seq']) == item['seq'] == i
        key = row['project'], row['arm']
        assert list(key) == plan['order'][i-1]
        outcomes[str(i)] = detail(row, checks[str(i)], item, initial[key])
    measures = {}
    for stage in ('draft', 'review'):
        groups = {}
        for arm in ('air', 'feedback'):
            group = [r for r in rows if r['stage'] == stage and r['arm'] == arm]
            groups[arm] = {r['project']:outcomes[r['seq']]['source_pass'] for r in group}
            assert sum(int(r['solved']) for r in group) == totals['groups'][arm][
                'draft' if stage == 'draft' else 'final']
        measures[stage] = dict(source_pass={k:sum(v.values()) for k,v in groups.items()},
                               paired=compare(groups['air'], groups['feedback']))
    for arm in ('air','feedback'):
        group = [r for r in rows if r['arm'] == arm]
        assert sum(int(r['tokens']) for r in group) == totals['groups'][arm]['tokens']
        assert round(sum(float(r['seconds']) for r in group),3) == totals['groups'][arm]['seconds']
    data = dict(same_draft_inputs_as_prior=old['draft']==plan['draft'], turns=outcomes, **measures)
    f.save(Path('audit.json'), data)
    print(measures)


if __name__ == '__main__':
    main()
