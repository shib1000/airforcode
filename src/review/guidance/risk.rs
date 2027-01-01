//! Match edits to syntax tokens. These are prompts to check a behavior,
//! independent of test outcomes or the scoring policy.
use crate::symbols::Facts;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

struct Rule {
    kind: &'static str,
    triggers: &'static [&'static str],
    check: &'static str,
    // A mention can help locate a candidate test. It cannot prove coverage.
    clues: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        kind: "boundary",
        triggers: &["<", "<=", ">", ">="],
        check: "Exercise equality and both sides of the limit.",
        clues: &["equal_limit", "exact", "boundary", "at_limit"],
    },
    Rule {
        kind: "presence",
        triggers: &[
            "None",
            "null",
            "nil",
            "undefined",
            "not",
            "!",
            "Some",
            "is_none",
            "is_some",
        ],
        check: "Distinguish absent inputs from zero, false and empty values.",
        clues: &["none", "nil", "null", "zero", "false", "empty"],
    },
    Rule {
        kind: "condition",
        triggers: &[
            "if", "else", "elif", "case", "match", "switch", "&&", "||", "and", "or", "==", "!=",
            "===", "!==", "?",
        ],
        check: "Exercise both outcomes, including the fallback path.",
        clues: &["fallback", "default", "otherwise", "else"],
    },
    Rule {
        kind: "iteration",
        triggers: &[
            "for",
            "while",
            "yield",
            "zip",
            "iter",
            "next",
            "map",
            "filter",
            "collect",
            "range",
            "into_iter",
            "iterator",
        ],
        check: "Try empty, single-use and partial inputs. Check lazy consumption.",
        clues: &[
            "empty",
            "lazy",
            "iterator",
            "generator",
            "partial",
            "exhaust",
        ],
    },
    Rule {
        kind: "precision",
        triggers: &[
            "round",
            "format",
            "toFixed",
            "float",
            "Decimal",
            "normalize",
            "abs",
            "%",
            "parseFloat",
            "floor",
            "ceil",
        ],
        check: "Check signs, caller precision, rounding, scale and special values.",
        clues: &[
            "precision",
            "round",
            "scale",
            "negative",
            "format",
            "decimal",
        ],
    },
    Rule {
        kind: "ordering",
        triggers: &[
            "reverse", "reversed", "sort", "sorted", "first", "last", "find", "finditer", "sub",
            "search", "pop", "shift", "index", "split",
        ],
        check: "Try repeated matches, reversed order, ties and missing matches.",
        clues: &["repeat", "order", "last", "first", "duplicate", "multiple"],
    },
    Rule {
        kind: "state",
        triggers: &[
            "append", "extend", "push", "insert", "remove", "clear", "delete", "del", "update",
            "add", "copy", "clone", "slice", "+=", "-=", "++", "--", "self", "this",
        ],
        check: "Check shared state, returned copies and repeated calls.",
        clues: &["copy", "snapshot", "mutat", "unchanged", "twice"],
    },
    Rule {
        kind: "errors",
        triggers: &[
            "throw", "raise", "except", "catch", "try", "finally", "panic", "Err", "unwrap",
            "expect", "error", "?", "defer",
        ],
        check: "Exercise invalid inputs, error type and cleanup on failure.",
        clues: &[
            "raise", "throw", "error", "panic", "invalid", "fail", "reject",
        ],
    },
    Rule {
        kind: "result",
        triggers: &["return", "yield", "Ok"],
        check: "Verify return value, type and empty result behavior.",
        clues: &["==", "equal", "expect", "assert_eq", "isinstance", "!="],
    },
];

fn changed<'a>(
    a: &'a [(usize, &[String])],
    b: &[(usize, &[String])],
) -> Vec<(usize, &'a [String])> {
    let mut counts = BTreeMap::new();
    for &(_, tokens) in b {
        *counts.entry(tokens).or_insert(0usize) += 1;
    }
    let mut result = vec![];
    for &(line, tokens) in a {
        let n = counts.entry(tokens).or_default();
        if *n == 0 {
            result.push((line, tokens));
        } else {
            *n -= 1;
        }
    }
    result
}

fn lines(file: Option<&Facts>, bounds: Span) -> Vec<(usize, &[String])> {
    let Some(src) = file.and_then(|f| f.evidence.as_ref()) else {
        return vec![];
    };
    let (start, end) = bounds.unwrap_or((1, usize::MAX));
    src.tokens
        .range(start..=end)
        .map(|(&n, t)| (n, t.as_slice()))
        .collect()
}

type Span = Option<(usize, usize)>;
fn compare(old: &[(usize, &[String])], new: &[(usize, &[String])], scope: &str) -> Vec<Value> {
    if old.iter().map(|x| x.1).eq(new.iter().map(|x| x.1)) {
        return vec![];
    }
    let added = changed(new, old);
    let removed = changed(old, new);
    if added.is_empty() && removed.is_empty() {
        return vec![
            json!({"scope":scope,"kind":"ordering","side":"current","line":new[0].0,
            "suggestion":"Verify the order of operations and side effects."}),
        ];
    }
    let mut seen = BTreeSet::new();
    let mut result = vec![];
    for (side, rows) in [("current", added), ("base", removed)] {
        for (n, tokens) in rows {
            let matched = RULES
                .iter()
                .filter(|r| tokens.iter().any(|s| r.triggers.contains(&s.as_str())));
            result.extend(matched.filter(|r| seen.insert(r.kind)).map(
                |r| json!({"scope":scope,"kind":r.kind,"line":n,"side":side,"suggestion":r.check}),
            ));
        }
    }
    result
}

fn region(file: Option<&Facts>, span: Span, module: bool) -> Vec<(usize, &[String])> {
    if module {
        let Some(f) = file else { return vec![] };
        let mut defs = f.functions.iter().peekable();
        return lines(file, None)
            .into_iter()
            .filter(|(n, _)| {
                while defs.peek().is_some_and(|d| d.end < *n) {
                    defs.next();
                }
                defs.peek().is_none_or(|d| *n < d.line)
            })
            .collect();
    }
    if span.is_none() {
        return vec![];
    }
    lines(file, span)
}

pub fn analyze(before: Option<&Facts>, now: Option<&Facts>) -> Vec<Value> {
    let a = before.map(Facts::definitions).unwrap_or_default();
    let b = now.map(Facts::definitions).unwrap_or_default();
    let keys: BTreeSet<_> = a.keys().chain(b.keys()).collect();
    let mut result = compare(
        &region(before, None, true),
        &region(now, None, true),
        "<module>",
    );
    for key in keys {
        let (left, right) = (a.get(key), b.get(key));
        if left.zip(right).is_some_and(|(x, y)| x.digest == y.digest) {
            continue;
        }
        let old = region(before, left.map(|f| (f.line, f.end)), false);
        let new = region(now, right.map(|f| (f.line, f.end)), false);
        result.extend(compare(&old, &new, key.0));
    }
    result
}

pub(super) fn precautions(facts: &Facts, span: Span) -> Vec<Value> {
    let tokens = lines(Some(facts), span);
    RULES
        .iter()
        .filter_map(|rule| {
            let (line, _) = tokens
                .iter()
                .find(|(_, row)| row.iter().any(|s| rule.triggers.contains(&s.as_str())))?;
            Some(json!({"kind":rule.kind,"line":line,"suggestion":rule.check}))
        })
        .take(3)
        .collect()
}

pub fn mentioned(kind: &str, text: &str) -> bool {
    RULES
        .iter()
        .find(|r| r.kind == kind)
        .is_some_and(|r| r.clues.iter().any(|s| text.contains(s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_deleted_checks_and_groups_repeated_tokens() {
        let old = vec!["throw".to_string()];
        let new = vec!["iter".to_string(), "next".to_string()];
        let signals = compare(&[(1, &old)], &[(2, &new)], "f");
        assert_eq!(signals.len(), 2);
        assert_eq!(signals[0]["kind"], "iteration");
        assert_eq!(signals[1]["side"], "base");
        assert_eq!(signals[1]["kind"], "errors");
    }
}
