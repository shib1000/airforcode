# Reading the study, section by section

**The question for a team** is where an agent can attempt a small refactor with ordinary review, and where a maintainer should first add tests or simplify the code.

The source is Markus Borg, Nadim Hagatulah, Adam Tornhill and Emma Söderberg, *Code for Machines, Not Just Humans: Quantifying AI-Friendliness with Code Health Metrics*, arXiv:2601.02200v1, January 2026. Page numbers below refer to the supplied 12-page PDF. The practical rules in this project are an independent interpretation. The authors did not evaluate this scanner. The JavaScript, TypeScript, Go and Rust checks extend the ideas beyond the Python sample.

## Abstract and §1 · What counts as success? (pp. 1–2)

An agent can make code look cleaner while changing what it does. The authors treat a refactoring as behavior-preserving if the original tests still pass. They assess improvement separately using CodeScene CodeHealth (CH). A successful refactoring in the paper needs both.

For a real change, start with a known passing test suite, save a structural baseline, rerun the same tests after the edit, and inspect the diff. The table shows how to interpret those two results.

| Original tests after the change | Local structure score | Decision |
|---|---|---|
| Fail | Any result | Investigate the behavioral change first. |
| Pass | Increases | Candidate improvement. Check edge cases and review the diff. |
| Pass | Unchanged | Look for benefits the checks miss, such as clearer names. |
| Pass | Decreases | Review new findings and decide whether the trade-off is worthwhile. |
| Unavailable, skipped or already failing | Any result | Behavior remains unresolved. Establish a reliable baseline. |

A passing suite provides evidence for the cases it exercises. Two implementations can still differ on untested inputs.

## §2 · The three signals (p. 2)

- **§2.1 Maintainability.** CodeScene combines the count and severity of code smells. For Python the paper mentions 25 checks. Its file score ranges from 1 to 10. Healthy starts at 9, Warning spans 4 to below 9, and Alert is below 4. The paper pools Warning and Alert into Unhealthy. Its exact formula is unavailable in the text. This project defines independent 0–100 rules. Dividing our result by ten does not give CH.
- **§2.2 Perplexity (PPL).** This measures how surprising a sequence of tokens is to a particular language model. It is the exponential of average negative log probability. A model can easily predict familiar code that still has a subtle defect.
- **§2.3 Comprehension.** Small confusing patterns can trip up humans and models, yet a file-wide average may hide the difficult line. The scanner points to specific definitions, expressions and branches.
- **§2.4 Refactoring.** A coding agent can use context and tools around a model. Direct model output and an agent using that same model can have different edit strategies. Track the model, tools and task when evaluating your own results.

Source lines of code (SLOC) provide size context in the paper. The report displays that count. A long file alone incurs no penalty. A long function is a separate local check.

## §3 · How the authors tested the idea (pp. 3–4)

| Section | Study design | Consequence for the project |
|---|---|---|
| 3.1 | From over 13 million CodeContests solutions the authors selected 5,000 distinct, passing Python 3 programs of 60–120 SLOC, each with a detected smell. They stripped comments and standalone strings, controlled similarity and sampled by CH. | Start with Python. Report the scan scope. A production package, service or monorepo can differ greatly from these inputs. |
| 3.2 | Gemma, GLM, Granite, GPT and Qwen ran on the full set. Sonnet 4.5 and Claude Code each used a smaller set of 1,000. | Keep results specific to a given agent and workflow. |
| 3.3 · RQ1 | The authors compared PPL across CH groups for five models after filtering upper-tail outliers. They used rank tests, corrected for multiple comparisons and reported effect sizes. | Ask whether a difference is large enough to matter in practice. |
| 3.4 · RQ2 | Each approach attempted a single refactor per sample. Any failed original test counted as a break. The authors compared break rates and separately measured CH changes. | Use the same tests before and after. Report static improvement independently. |
| 3.5 · RQ3 | Shallow decision trees compared CH, PPL and SLOC. The authors used five-fold cross-validation and checked the conclusion with logistic regression. Token count overlapped with SLOC. | Avoid treating correlated measurements as independent proof. No predictive model is fitted here. |

The study prompt and the agent setup on page 4 describe experimental conditions. They do not define the tasks or permissions of this tool. The scanner neither calls a model nor edits a target.

## §4 · What happened (pp. 4–8)

### §4.1 · Five recurring problems

Figure 1 shows a narrow size range and relatively few very low-CH examples. Nine smells appeared in the sample. These are the five most frequent. The reported counts can overlap.

| Study smell | Reported count | Local approximation | First review question |
|---|---:|---|---|
| Bumpy Road Ahead | 4,901 | Multiple outer blocks that each contain nested logic | Can I test each stage independently? |
| Complex Method | 3,572 | Count independent decisions within a scope | Which paths lack tests? |
| Deep, Nested Complexity | 2,433 | Maximum control depth | What must be true to reach the innermost statement? |
| Complex Conditionals | 1,328 | Largest Boolean expression in a condition | Would extracting a predicate change short-circuit behavior? |
| Excessive Function Arguments | 724 | Parameter count excluding a leading self or cls | Which callers depend on argument order and defaults? |

The counts describe prevalence. They do not tell us how much each smell contributes to failures. The [local thresholds and penalties](scoring.md) are explicit design choices.

### §4.2 · RQ1, does predictability track maintainability?

Table 1 reports statistically significant differences for four models. The directions differ and all effect sizes are negligible. This offers little practical support for a file-level PPL check. The tool needs no token probabilities or model credentials.

### §4.3 · RQ2, how often did tests break?

The following percentages are 100 minus the pass percentages printed in Table 2. The gap column gives the study's reported reduction in percentage points (pp), using the unrounded data.

| Approach | Healthy break rate | Unhealthy break rate | Gap (pp) |
|---|---:|---:|---:|
| Qwen | 19.28% | 27.84% | 8.58 |
| GPT | 35.87% | 47.02% | 11.15 |
| GLM | 39.86% | 49.98% | 10.16 |
| Gemma | 44.26% | 59.42% | 15.12 |
| Granite | 53.54% | 62.83% | 9.29 |
| Sonnet | 13.23% | 15.97% | 2.74 |
| Claude Code | 3.81% | 5.19% | 1.38 |

The first five comparisons were statistically significant. Their **relative** risk reductions were roughly 15–31%. The smaller Sonnet and Claude Code comparisons were inconclusive. Table 2 uses 2,501 Healthy and 2,499 Unhealthy samples in the larger runs, and 499 and 501 in the smaller runs. The sampling footnote explains the CH = 9 boundary issue.

Table 3 shows why preserving behavior and improving structure need different measures. For Claude Code on Healthy inputs, 480 of 499 passed but only 96 of 499 both passed and improved CH. For Sonnet those counts were 433 and 250. Conservative edits can preserve tests while doing little to measured structure.

### §4.4 · RQ3, how much should we trust a score?

CH was the first split in all five explanatory trees. Table 4 reports an area under the ROC curve (AUC) of **0.544–0.565**. An AUC of 0.5 represents random ranking. The models separated individual failures poorly even with their strongest feature. The regression check also found a positive association with CH. Figures 2 and 3 illustrate why a population trend still leaves substantial uncertainty for one file.

A score of 89 on the example project means that its files averaged 89 points under our rules. It does not imply an 89% chance of success. Two files still call for high-priority review.

## §5 · Applying the findings (pp. 8–9)

- **§5.1 Interpretation.** Treat code structure and model confidence as different signals. A cautious agent may avoid hard edits altogether.
- **§5.2 Practice.** Start with small, observable tasks. On a high-priority file, identify invariants, add characterization tests and involve a maintainer. Require a diff review even for routine work.
- **§5.3 Research.** The authors suggest dependencies, type safety and side effects as future research. Here, local import cycles add a structural penalty. Call patterns, import relationships and annotation counts provide context. Their value for AI refactoring is unvalidated.
- **§5.4 Limits.** The study concerns one-pass refactoring of short competitive programs. Generated documentation, test writing, broad migrations and multi-service edits may behave differently. There were few very low-CH samples, the models were stochastic and group sizes varied. Observed association alone cannot establish causation.

## §6, references and appendices (pp. 9–12)

The conclusion proposes expanding the research to production code, other languages, poorer-quality code and future models. The acknowledgments and bibliography give the research context, including a replication package in reference 7. This project uses the supplied paper as its basis and does not depend on that dataset or package.

Appendix A discusses consent around secondary use of contest submissions. The example here uses original synthetic code. Appendix B contrasts cosmetic and structural refactoring summaries. An agent's statement that it preserved behavior still needs verification.

## A small validation exercise for your team

For each change, log the starting file priority, task, agent and model version, test command, original result, new result, score change and reviewer decision. Keep failed attempts. For comparable tasks with passing baselines, calculate breaks divided by attempts for each priority. Report sample sizes, missing outcomes and how often an agent made no substantive edit. Revisit the thresholds if local outcomes disagree with the ranking.
