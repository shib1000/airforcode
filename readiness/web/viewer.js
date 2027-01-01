// Dialogs, JSON import/export and event handlers for the offline report.
function scoreComparison() {
  const {ai, human} = data.readiness;
  const gap = Math.round(ai.score*10) - Math.round(human.score*10);
  const higher = gap > 0 ? audiences.ai : audiences.human;
  const headline = gap ? `${higher} is ${(Math.abs(gap)/10).toFixed(1)} points higher.` :
    "Both readiness scores have the same total.";
  const points = d => d ? `${Number((d.score*d.weight/100).toFixed(3))} / ${d.weight}` : "—";
  const dimensions = new Map([...ai.dimensions,...human.dimensions].map(d=>[d.id,d]));
  const rows = [...dimensions.values()].map(d => `<tr><td>${esc(d.label)}</td><td>${d.score.toFixed(1)}</td>
    <td>${points(ai.dimensions.find(item=>item.id===d.id))}</td>
    <td>${points(human.dimensions.find(item=>item.id===d.id))}</td></tr>`);
  return `<p><strong>${headline}</strong> Agent instructions count only toward AI readiness. Contributor guidance counts only toward human readiness. AI readiness gives more weight to context efficiency. Human readiness gives more weight to documentation.</p>
    <h3>How the totals add up</h3>
    <p>The full-scan Code Structure Score of ${data.summary.score}/100 carries 25% of each total. The last two columns show points earned out of the points available.</p>
    <table class="contributions"><thead><tr><th>Dimension</th><th>Score</th><th>AI points</th><th>Human points</th></tr></thead>
    <tbody>${rows.join("")}</tbody><tfoot><tr><th colspan="2">Readiness / 100</th><th>${ai.score.toFixed(1)}</th><th>${human.score.toFixed(1)}</th></tr></tfoot></table>
    <p>Multiply each dimension score by its weight, then add the points and round the total to one decimal. A dash means that dimension has no weight. Language filters leave these project totals unchanged.</p>`;
}

function method() {
  const rows = Object.values(rubric.rules).map(r =>
    `<tr><td>${esc(r.title)}<br><small>${esc(r.unit)}</small></td><td>≥ ${r.threshold} (−${r.points})</td><td>≥ ${r.severe} (−${r.severe_points})</td></tr>`);
  return `<h3>What the three scores measure</h3>
    ${Object.values(guide).map(item=>`<p><strong>${esc(item.label)}</strong> · ${esc(item.description)}</p>`).join("")}
    <p>Each readiness score is a weighted average of six dimensions. Both use the full-scan Code Structure Score (25%), testability (20%) and development setup (10%). The remaining 45% depends on the audience.</p>
    <p>AI readiness gives 15% each to agent instructions, documentation and context efficiency. Human readiness gives 15% to contributor guidance, 20% to documentation and 10% to context efficiency. Context efficiency uses file size and direct local imports.</p>
    <p>Guide checks look for English text patterns. A match does not establish accuracy. The scanner never runs commands in the repository. These experimental scores do not predict task success.</p>
    <h3>How file structure is scored</h3>
    <p>Each scored file starts at 100. Subtract the larger applicable penalty once per rule per scope, down to zero. Duplicate bodies count per function and import cycles per file. The Code Structure Score averages these file scores. Tests and documentation have no effect on this value. The language filter changes the displayed average, while both readiness scores stay fixed.</p>
    <table><thead><tr><th>Structural check</th><th>First threshold</th><th>Higher threshold</th></tr></thead><tbody>${rows.join("")}</tbody></table>
    <p>Python and Rust use these defaults. The languages below override selected thresholds. Point deductions stay the same.</p>
    ${Object.entries(data.languageLimits).map(([lang,rules]) => `<p><strong>${esc(lang)}</strong> · ${Object.entries(rules).map(([k,pair])=>esc(rubric.rules[k].title)+" "+pair.map(number).join(" / ")).join(" · ")}</p>`).join("")}
    <h3>Review priority</h3>
    <p>High means a score below ${rubric.highBelow}. Routine requires at least ${rubric.routineFrom}, test evidence, no detected import cycle and no flagged external calls or language-specific review notes. Review-only findings affect priority without subtracting points. Other files get guided review.</p>
    <p>Test evidence means a possible test link, or at least ${rubric.coverageMin}% statement coverage where supplied. A test link alone tells you nothing about passing tests or exercised branches.</p>
    <h3>Research basis</h3>
    <p>Borg et al. (2026), <i>Code for Machines, Not Just Humans</i>, studied 5,000 Python contest solutions. Better maintainability correlated with fewer refactoring failures for five medium-sized models. Prediction for an individual edit was weak.</p>
    <p>These rules and cutoffs are local heuristics. The score differs from CodeScene CodeHealth and cannot estimate the probability that an agent will succeed. See docs/study.md for the section guide.</p>`;
}

function modal(kind, selection) {
  const c = data.comparison;
  const contents = {
    dimension: () => dimensionDetails(selection),
    exclusions: () => ["Excluded paths", `<p>The scanner skipped these names or relative paths before scoring.</p>
      <ul>${data.scope.exclude.map(path => `<li><code>${esc(path)}</code></li>`).join("")}</ul>
      <p>To change the scope, run a new scan. Use the same exclusions for a before-and-after comparison.</p>`],
    method: () => ["Methodology", method()],
    compare: () => ["Compare scores", scoreComparison()],
    signals: () => ["Project signals", `<p>These checks detect filenames and possible test relationships. Verify the commands, contents and test results before delegation.</p>
      <h3>Test evidence</h3><p>${data.tests} files contain possible tests, including inline Rust tests. ${data.files.filter(f=>f.coverage).length} application files have supplied coverage. ${data.empty} empty or documentation-only files were excluded.</p>
      ${data.signals.map(s=>`<h3>${esc(s.label)}</h3><p>${s.paths.map(esc).join("<br>") || "No matching file found."}</p>`).join("")}`],
    issues: () => ["Scan limits", `<p>Only non-empty supported application files are scored. Test files provide context. Review skipped paths before using the summary.</p>
      ${data.issues.map(i=>`<h3>${esc(i.path)}</h3><p>${esc(i.reason)}</p>`).join("")}`],
    changes: () => ["Baseline comparison", `<p>A regression means a lower file score, a higher review priority, or a new high-priority file. Missing paths can also be renames.</p>
      <h3>Regressions</h3><p>${c.regressions.map(esc).join("<br>")||"None"}</p><h3>Missing paths</h3><p>${c.removed.map(esc).join("<br>")||"None"}</p>
      <h3>New or changed assessments</h3>${data.files.filter(f=>f.change.new||f.change.delta||f.change.previous!==f.priority).map(f=>context(esc(f.path),delta(f))).join("") || "None"}`],
    load: () => ["Open a scan", `<p>Choose a JSON report exported by AIR for Code. It stays in this browser tab.</p>
      <h3>Readiness report</h3><input aria-label="Readiness report" id="upload" type="file" accept=".json,application/json"><p id="problem" role="alert"></p>
      <h3>Scan a different project</h3><p>From the scanner directory, run this command with your project path, then choose the resulting JSON file above.</p>
      <pre>./airforcode /path/to/project --json scan.json</pre>`]
  };
  const [title, body] = contents[kind]();
  $("dialogTitle").textContent = title;
  $("dialogBody").innerHTML = body;
  $("dialog").showModal();
  $("dialog").scrollTop = 0;
  if (kind==="load") $("upload").onchange = load;
}

const integer = n => Number.isSafeInteger(n) && n >= 0;
const strings = list => Array.isArray(list) && list.every(item => typeof item === "string");
const check = condition => { if (!condition) throw Error("Invalid scan"); };
const expectedLimits = data.languageLimits;

function validateStats(s) {
  check(s.score===null || Number.isFinite(s.score));
  check(integer(s.sloc) && integer(s.supported));
  check(levels.every(p=>integer(s.counts[p])));
}

function validateFile(f, comparison) {
  check(typeof f.path==="string" && levels.includes(f.priority));
  check(integer(f.score) && f.score<=100 && supportedLanguages.includes(languageOf(f)));
  check([f.functions,f.annotated,f.sloc].every(integer));
  check([f.tests,f.reasons,f.imports,f.dependents].every(strings));
  if (f.indirectTests !== undefined) check(strings(f.indirectTests));
  if (f.coverage) check([f.coverage.total,f.coverage.covered].every(integer));
  if (comparison || f.change) check(f.change.new===true || Number.isSafeInteger(f.change.delta));
  validateFindings(f);
}

function validateFindings(f) {
  check(Array.isArray(f.effects) && f.effects.every(e=>integer(e.line)));
  if (f.checks) check(Array.isArray(f.checks) && f.checks.every(n=>integer(n.line)));
  check(Array.isArray(f.findings));
  for (const i of f.findings) {
    check(Object.hasOwn(rubric.rules,i.rule));
    check([i.line,i.value,i.points,i.threshold ?? 0].every(integer));
  }
}

const validScore = n => Number.isFinite(n) && n >= 0 && n <= 100 && Number.isInteger(n*10);

function validateProfile({score, dimensions}) {
  check(validScore(score) && dimensions.length === 6);
  check(new Set(dimensions.map(d=>d.id)).size === dimensions.length);
  for (const d of dimensions) {
    check(strings([d.id,d.label,d.action]) && strings(d.evidence) && d.evidence.length);
    check(validScore(d.score) && integer(d.weight) && d.weight > 0);
  }
  check(dimensions.reduce((sum,d)=>sum+d.weight,0) === 100);
  const total = dimensions.reduce((sum,d)=>sum+d.score*10*d.weight,0);
  check(Math.round(total/100) === score*10);
}

function validateReadiness(result) {
  check(result.version === 1 && ["complete","empty","partial","single-file"].includes(result.status));
  for (const key of Object.keys(audiences)) {
    const profile = result[key], dims = profile.dimensions;
    check(Array.isArray(dims));
    if (result.status !== "complete") {
      check(typeof result.message === "string" && profile.score === null && !dims.length);
      continue;
    }
    validateProfile(profile);
  }
}

function validate(report) {
  check(report.schema===schema && JSON.stringify(report.rubric)===JSON.stringify(rubric));
  check(typeof report.project==="string" && typeof report.created==="string");
  check(integer(report.tests) && integer(report.empty));
  check(Array.isArray(report.issues) && report.issues.every(i=>i && typeof i.path==="string"));
  check(Array.isArray(report.signals) && report.signals.every(s=>strings(s.paths)));
  if (report.scope) check(strings(report.scope.exclude));
  validateReadiness(report.readiness);
  validateStats(report.summary);
  validateLanguages(report);
  const c=report.comparison;
  if(c) check([c.matched,c.added].every(integer) && [c.removed,c.regressions].every(strings));
  check(Array.isArray(report.files));
  report.files.forEach(f=>validateFile(f,c));
}

function validateLanguages(report) {
  check(JSON.stringify(report.languageLimits)===JSON.stringify(expectedLimits));
  for (const [name,stats] of Object.entries(report.languages)) {
    check(supportedLanguages.includes(name) && integer(stats.files));
    validateStats(stats);
  }
}

async function load() {
  const file = $("upload").files[0];
  if (!file) return;
  const previous=data;
  try {
    const next = JSON.parse(await file.text());
    validate(next);
    data = next;
    reset();
    $("dialog").close();
  } catch {
    data=previous;
    reset();
    $("problem").textContent="Select a JSON scan from the same version of AIR for Code.";
  }
}

function refresh() {
  state.page = 0;
  state.selected = null;
  state.tab = "findings";
  renderFiles();
}

function reset() {
  state.language = "";
  $("query").value = $("filter").value = "";
  state.sort="priority";
  state.direction=1;
  renderReadiness();
  overview();
  refresh();
}

$("export").onclick = () => {
  const link=document.createElement("a");
  link.href=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)+"\n"],{type:"application/json"}));
  const name = data.project.replace(/[^\w.-]/g, "-") || "project";
  link.download = isSelfReport(data.project) ? "airforcode-report.json" : name + "-airforcode.json";
  link.click();
  setTimeout(()=>URL.revokeObjectURL(link.href),1000);
};
$("close").onclick=()=>$("dialog").close();
$("filter").onchange=refresh;
$("query").oninput=refresh;
$("readiness").onclick=event=>{
  const button = event.target.closest("[data-audience]");
  if (button) modal("dimension", button.dataset);
};
$("languages").onclick=event=>{
  const button=event.target.closest("[data-language]");
  if(!button) return;
  state.language=button.dataset.language;
  $("query").value=$("filter").value="";
  overview();
  refresh();
  $("languages").querySelector('[aria-pressed="true"]')?.focus({preventScroll:true});
};
$("detail").onclick=event=>{
  const button=event.target.closest("[data-tab]");
  if(!button) return;
  const {tab}=button.dataset;
  state.tab=tab;
  detail();
  $("detail").querySelector(`[data-tab="${tab}"]`).focus({preventScroll:true});
};
document.addEventListener("click", event=>{
  const button=event.target.closest("button");
  if(!button) return;
  const {priority, step, sort, modal:kind}=button.dataset;
  if(kind) modal(kind);
  if(button.id==="reset") reset();
  if(priority) {
    $("filter").value=$("filter").value===priority ? "" : priority;
    refresh();
  }
  if(step) {
    state.page+=Number(step);
    renderFiles();
  }
  if(sort) sortBy(sort);
});

function sortBy(sort) {
  state.direction = state.sort === sort ? -state.direction : sort === "findings" ? -1 : 1;
  state.sort = sort;
  refresh();
}

reset();
