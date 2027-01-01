//! Rank by actual task matches. Structural priority only breaks ties.
use super::{Context, Target};
use crate::model::File;
use std::collections::BTreeSet;

fn stem(mut word: String) -> String {
    if word.len() > 5 && word.is_ascii() {
        for ending in ["ing", "ed", "es", "s", "e"] {
            if word.ends_with(ending) && !word.ends_with("ss") {
                word.truncate(word.len() - ending.len());
                break;
            }
        }
    }
    word
}

fn words(text: &str) -> BTreeSet<String> {
    let mut normalized = String::new();
    let mut lower = false;
    for ch in text.chars() {
        if ch.is_uppercase() && lower {
            normalized.push(' ');
        }
        normalized.push(ch);
        lower = ch.is_lowercase();
    }
    normalized
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|s| {
            s.len() > 1
                && !matches!(
                    s.as_str(),
                    "the"
                        | "fix"
                        | "for"
                        | "and"
                        | "or"
                        | "an"
                        | "to"
                        | "in"
                        | "of"
                        | "with"
                        | "from"
                        | "is"
                        | "should"
                        | "when"
                        | "on"
                        | "it"
                        | "as"
                        | "change"
                        | "repair"
                        | "return"
                        | "def"
                        | "fn"
                        | "function"
                        | "py"
                        | "js"
                        | "ts"
                        | "rs"
                )
        })
        .map(stem)
        .collect()
}

fn overlaps(task: &BTreeSet<String>, s: &str) -> usize {
    if task.is_empty() {
        return 0;
    }
    words(s).intersection(task).count()
}

#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Match {
    failure: bool,
    changed: bool,
    symbol: usize,
    exact: bool,
    tests: usize,
    path: usize,
    context: usize,
    api: bool,
}

fn changes<'a>(ctx: &'a Context, file: &File) -> Option<&'a serde_json::Value> {
    ctx.changes.get(file.path.as_str()).copied()
}

fn matched(t: &Target, ctx: &Context, task: &BTreeSet<String>) -> Match {
    let mut hit = Match::default();
    let file = t.file;
    let change = changes(ctx, file);
    hit.path = overlaps(task, &file.path);
    if let Some(f) = t.function {
        let item = change.and_then(|c| {
            c["functions"]
                .as_array()?
                .iter()
                .find(|v| v["line"] == f.line && v["name"] == f.scope && v["change"] != "removed")
        });
        hit.changed = item.is_some();
        hit.api =
            change.is_some_and(|c| {
                c["apiChanges"].as_array().into_iter().flatten().any(|v| {
                    v["symbol"] == f.scope && v["side"] == "current" && v["line"] == f.line
                })
            });
        hit.failure = item.is_some_and(|v| {
            v["tests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|id| ctx.review["tests"][id.as_str().unwrap()]["status"] == "failed")
        });
        let symbol = words(&f.scope);
        let leaf = words(&f.name);
        hit.exact = !leaf.is_empty() && leaf.is_subset(task);
        if !task.is_empty() {
            hit.tests = ctx
                .selection
                .candidates(&file.path, &f.name, Some(file))
                .iter()
                .map(|c| overlaps(task, &c.case.name))
                .max()
                .unwrap_or_default();
        }
        hit.symbol = symbol.intersection(task).count();
    } else {
        hit.changed = change.is_some_and(|c| {
            c["outsideFunctions"] == true || c["functions"].as_array().unwrap().is_empty()
        });
    }
    hit
}

fn body_match(t: &Target, ctx: &Context, task: &BTreeSet<String>) -> (usize, usize) {
    if task.is_empty() {
        return (0, 0);
    }
    let facts = &ctx.index[&t.file.path];
    let src = facts.evidence.as_ref().unwrap();
    let mut defs = facts.functions.iter().peekable();
    let (start, end) = t.function.map_or((1, usize::MAX), |f| (f.line, f.end));
    let mut best = (0, 0);
    for (&line, tokens) in src.tokens.range(start..=end) {
        if t.function.is_none() {
            while defs.peek().is_some_and(|f| f.end < line) {
                defs.next();
            }
            if defs.peek().is_some_and(|f| f.line <= line) {
                continue;
            }
        }
        let count = overlaps(task, &tokens.join(" "));
        if count > best.0 {
            best = (count, line);
        }
    }
    best
}

fn relevant(ctx: &Context, t: &Target, m: &Match, has_task: bool) -> bool {
    if m.changed {
        return true;
    }
    if ctx.review["status"] == "failed" {
        return false;
    }
    if has_task {
        return *m != Match::default();
    }
    if ctx.review.is_object() {
        return false;
    }
    t.function.is_some() || ctx.index[&t.file.path].functions.is_empty()
}

pub(super) fn select<'a>(ctx: &Context<'a>, description: Option<&str>) -> (Vec<Target<'a>>, usize) {
    let task = words(description.unwrap_or(""));
    let mut found = vec![];
    for &file in ctx.files.values() {
        let facts = &ctx.index[&file.path];
        let defs = facts.functions.iter().map(Some).chain([None]);
        for function in defs {
            let mut t = Target {
                file,
                function,
                focus: 0,
            };
            let mut m = matched(&t, ctx, &task);
            (m.context, t.focus) = body_match(&t, ctx, &task);
            if !relevant(ctx, &t, &m, description.is_some()) {
                continue;
            }
            found.push((m, t));
        }
    }
    found.sort_by_key(|(_, t)| {
        (
            crate::model::rank(t.file.priority),
            t.function.is_none(),
            t.file.path.as_str(),
        )
    });
    found.sort_by(|(a, _), (b, _)| b.cmp(a));
    // Don't let a single class or utility module fill the pre-edit context.
    if !ctx.review.is_object() && description.is_some() {
        let mut seen = BTreeSet::new();
        let (first, rest): (Vec<_>, Vec<_>) = found
            .into_iter()
            .partition(|(_, t)| seen.insert(t.file.path.as_str()));
        found = first;
        found.extend(rest);
    }
    let n = found.len();
    (found.into_iter().take(12).map(|(_, t)| t).collect(), n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_camel_and_snake_case() {
        assert_eq!(words("fix OrderTotal"), words("order_total"));
        assert_eq!(overlaps(&words("order total"), "order() + order()"), 1);
    }
}
