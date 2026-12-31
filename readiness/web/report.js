"use strict";
const $ = id => document.getElementById(id);
const esc = value => String(value).replace(/[&<>"']/g, c => ({
  "&":"&amp;", "<":"&lt;", ">":"&gt;", '"':"&quot;", "'":"&#39;"
}[c]));
const icon = id => `<svg class="icon" aria-hidden="true"><use href="#ico-${id}"/></svg>`;
const levels = ["High", "Guided", "Routine"];
const pill = p => `<span class="pill ${esc(p)}"><span class="dot"></span>${esc(p)}</span>`;
const number = n => n.toLocaleString("en-US");
const pageSize = 10;
const state = {language:"", selected:null, page:0, tab:"findings", sort:"priority", direction:1};
let data = JSON.parse($("report").textContent);
const schema = data.schema;
const rubric = data.rubric;

function gauge(score) {
  const marks = Array.from({length:64}, (_, i) => {
    const color = i < Math.round(64 * score / 100) ? "#614eeb" : "#e8e8f3";
    return `<path stroke="${color}" stroke-width="3.4" stroke-linecap="round" d="M70 5v10" transform="rotate(${i*360/64} 70 70)"/>`;
  }).join("");
  return `<div class="meter"><svg viewBox="0 0 140 140" aria-hidden="true">${marks}</svg>
    <div><strong>${score ?? "–"}</strong>out of 100</div></div>`;
}

function info(title, kind) {
  return `<div class="row-between"><h2>${title}</h2><button class="small" aria-label="About ${title}" data-modal="${kind}">${icon("info")}</button></div>`;
}

const languageOf = f => f.language;
const languageFiles = () => data.files.filter(f => !state.language || languageOf(f) === state.language);
const totalFindings = f => f.findings.length + (f.checks?.length || 0);
const supportedLanguages = ["Python", "JavaScript", "TypeScript", "Go", "Rust"];

function languageButtons() {
  const names = supportedLanguages.filter(name=>data.languages?.[name]);
  if (names.length < 2) return "";
  return ["", ...names].map(name=>{
    const count = name ? data.languages[name].files : data.files.length;
    return `<button data-language="${name}" aria-pressed="${state.language===name}">
      ${name || "All languages"} <span>${number(count)}</span></button>`;
  }).join("");
}

const isSelfReport = project => project.toLowerCase().replace(/[ -]/g, "") === "airforcode";

const guide = data.scoreGuide;
const audiences = {ai:esc(guide.ai.label), human:esc(guide.human.label)};

function readinessCard(key) {
  const {score, dimensions} = data.readiness[key];
  const rows = dimensions.map((d, index) => `
    <button class="dimension" data-audience="${key}" data-index="${index}" aria-haspopup="dialog">
      <span>${esc(d.label)}</span>
      <span class="track" aria-hidden="true"><i style="width:${d.score}%"></i></span>
      <strong>${d.score.toFixed(1)}</strong>${icon("chevron")}
    </button>`).join("");
  return `<article class="panel profile ${key}">
    <div class="row-between"><h2>${audiences[key]}</h2>
      <div class="total"><strong>${score.toFixed(1)}</strong> / 100</div></div>
    <p class="purpose">${esc(guide[key].description)}</p>
    ${rows}</article>`;
}

function renderReadiness() {
  const result = data.readiness;
  if (result.status !== "complete") {
    $("readiness").innerHTML = `<p class="notice">${esc(result.message)}</p>`;
    return;
  }
  $("readiness").innerHTML = `<div class="profiles">${Object.keys(audiences).map(readinessCard).join("")}</div>
    <div class="profile-hint">${icon("info")}<span>The full-scan Code Structure Score contributes 25% to each readiness score. Select a dimension for evidence.</span>
      <button class="link" data-modal="compare" aria-haspopup="dialog">Compare scores ${icon("arrow")}</button></div>`;
}

function dimensionDetails({audience, index}) {
  const d = data.readiness[audience].dimensions[index];
  const guides = d.id === "instructions" ? data.signals[3] :
    ["documentation", "contributing"].includes(d.id) ? data.signals[2] : null;
  const paths = guides?.paths?.length ? `<h3>${esc(guides.label)}</h3><p>${guides.paths.map(esc).join("<br>")}</p>` : "";
  return [d.label, `<p><strong>${audiences[audience]} · ${d.score.toFixed(1)} / 100</strong> · ${d.weight}% weight</p>
    <p>This dimension contributes ${(d.score*d.weight/100).toFixed(1)} of ${d.weight} possible points.</p>
    <h3>Evidence</h3><ul class="evidence">${d.evidence.map(line=>`<li>${esc(line)}</li>`).join("")}</ul>
    ${paths}<h3>${d.score===100?"What to maintain":"Suggested next step"}</h3><p>${esc(d.action)}</p>`];
}

function overview() {
  const {project, created, signals} = data;
  const files = languageFiles();
  const summary = state.language ? data.languages[state.language] : data.summary;
  const names = new Set(files.map(languageOf));
  const language = names.size===1 ? esc(languageOf(files[0])) : "source";
  $("languages").innerHTML = languageButtons();
  const date = new Date(created);
  document.title = isSelfReport(project)
    ? "Readiness overview · AIR for Code" : project + " · AIR for Code";
  const label = data.source?.repo && data.source?.tag
    ? `${data.source.repo} · ${data.source.tag} · ${String(data.source.commit).slice(0, 8)}` : project;
  $("metadata").innerHTML = `<span>${icon("folder")}${esc(label)}</span>
    <span>${icon("code")}${number(files.length)} ${language} ${files.length===1?"file":"files"} · ${number(summary.sloc)} source lines</span>
    ${data.engine ? `<span>${esc(data.engine)}</span>` : ""}
    <span>${icon("clock")}${date.toLocaleString("en-US",{month:"short",day:"numeric",year:"numeric",hour:"numeric",minute:"2-digit"})}</span>`;
  const bar = levels.filter(p => summary.counts[p]).map(p =>
    `<div class="${p}" style="flex:${summary.counts[p]}"></div>`).join("");
  const legend = levels.map(p => `<button class="legend ${p}" data-priority="${p}" aria-pressed="false">
    <span class="dot"></span>${p}<b>${number(summary.counts[p])}</b>
    <span>${Math.round(1000 * summary.counts[p] / (files.length || 1))/10}%</span></button>`).join("");
  const signal = (name, status, found) => `<button class="signal ${found ? "" : "missing"}" data-modal="signals">
    ${icon(found ? "check" : "minus")}${esc(name)}<b>${esc(status)}</b></button>`;
  $("overview").innerHTML = `<div class="panel score-card">${gauge(summary.score)}
    <div><h2>${esc(guide.structure.label)}</h2><p>${summary.score == null ? "No application files scored." : esc(guide.structure.description)}</p>
    ${state.language ? `<p class="scope-note">${esc(state.language)} only · Full scan ${data.summary.score}/100</p>` : ""}
    <button class="link" data-modal="method">Scoring guide ${icon("arrow")}</button></div></div>
    <div class="panel">${info("Review priority","method")}<div class="stack">${bar}</div>${legend}</div>
    <div class="panel signals">${info("Project signals","signals")}
    ${signal("Test evidence", summary.supported + " / " + files.length + " files", !!files.length && summary.supported === files.length)}
    ${signals.map(s => signal(s.label, s.paths.length ? "Found" : "Missing", s.paths.length)).join("")}</div>`;
  $("notices").innerHTML = "";
  if (data.issues.length || !files.length) {
    const text = files.length ? `Partial scan · ${data.issues.length} skipped` : "Inconclusive · No application code scored";
    $("notices").innerHTML += `<div class="notice warn">${text}<button data-modal="issues">View details</button></div>`;
  }
  const c = data.comparison;
  if (c) $("notices").innerHTML += `<div class="notice">${c.matched} files compared · ${c.regressions.length} regressions · ${c.added} added · ${c.removed.length} missing<button data-modal="changes">View changes</button></div>`;
}

function currentFiles() {
  const term = $("query").value.trim().toLowerCase();
  const priority = $("filter").value;
  const value = file => ({
    priority: levels.indexOf(file.priority), findings: totalFindings(file),
    path: file.path, score: file.score
  })[state.sort];
  return languageFiles().filter(f => (!priority || priority === f.priority) && f.path.toLowerCase().includes(term))
    .sort((a,b) => state.direction * (state.sort === "path" ?
      a.path.localeCompare(b.path) : value(a) - value(b)));
}

function row(file, index) {
  const parts = file.path.split("/");
  const name = parts.pop();
  return `<button class="row columns" data-index="${index}" aria-pressed="${state.selected === file}" title="${esc(file.path)}">
   <span class="filename">${icon("file")}<span><b>${esc(name)}</b>${parts.length ? `<small>${esc(parts.join("/"))}/</small>` : ""}</span></span>
   <span class="score"><b>${file.score}</b><span class="mini"><span style="width:${file.score}%"></span></span></span>
   <span class="num">${totalFindings(file)}</span>${pill(file.priority)}${icon("chevron")}</button>`;
}

function renderFiles() {
  const files = currentFiles();
  const total = files.length;
  const start = state.page * pageSize;
  const visible = files.slice(start, start + pageSize);
  if (!visible.includes(state.selected)) state.selected = visible[0] || null;
  $("fileCount").textContent = number(total);
  document.querySelectorAll(".legend").forEach(el => el.setAttribute("aria-pressed", el.dataset.priority === $("filter").value));
  document.querySelectorAll("[data-sort]").forEach(el => {
    el.querySelector("svg")?.remove();
    const active = el.dataset.sort === state.sort;
    el.setAttribute("aria-label","Sort by " + el.textContent + (active ? (state.direction===1?" (ascending)":" (descending)"):""));
    if (active) el.insertAdjacentHTML("beforeend",icon("down").replace('class="icon"',`class="icon" style="transform:rotate(${state.direction===1?0:180}deg)"`));
  });
  $("rows").innerHTML = visible.map(row).join("") || `<div class="empty">No matching files
      <button class="link" id="reset">Clear filters</button></div>`;
  const findings = files.reduce((sum,f)=>sum+totalFindings(f),0);
  $("pager").innerHTML = `<span>${total ? `${start+1}–${start+visible.length} of ${number(total)} files` : "0 files"}</span>
    ${total>pageSize ? `<button class="outline" data-step="-1" ${!start?"disabled":""}>Previous</button><button class="outline" data-step="1" ${start+visible.length===total?"disabled":""}>Next</button>` : `<span>${findings} ${findings===1?"finding":"findings"}</span>`}`;
  $("rows").querySelectorAll("[data-index]").forEach(btn => btn.onclick = () => {
    state.selected = visible[Number(btn.dataset.index)];
    state.tab = "findings";
    $("rows").querySelectorAll("button").forEach(b=>b.setAttribute("aria-pressed",b===btn));
    detail();
    if (matchMedia("(max-width:900px)").matches) {
      $("detail").focus({preventScroll:true});
      $("detail").scrollIntoView({block:"start",behavior:"smooth"});
    }
  });
  detail();
}

function finding(f) {
  const rule = rubric.rules[f.rule];
  return `<section class="finding"><div class="row-between"><h3>${esc(rule.title)}</h3><span class="deduction">−${f.points} pts</span></div>
    <div class="loc">L${f.line} · ${esc(f.scope)}${f.peer ? " → " + esc(f.peer) : ""}</div>
    <div class="metric">${f.value} ${esc(rule.unit)} · flagged from ${f.threshold ?? rule.threshold}</div><p>${esc(f.action || rule.action)}</p></section>`;
}

function context(title, text) {
  return `<section class="context"><h3>${title}</h3><p>${text}</p></section>`;
}

function tests(file) {
  const c = file.coverage;
  const paths = file.tests.map(esc).join("<br>");
  let evidence = c ? `${c.covered} of ${c.total} statements covered in supplied data. ` : "No coverage data supplied. ";
  evidence += paths ? `Linked tests are candidates only.<br>${paths}` : "No test matched by name or import.";
  return context("Test evidence",evidence);
}

function checkNotes(file) {
  return (file.checks || []).map(c => `<section class="finding">
    <div class="row-between"><h3>${esc(c.title)}</h3><span class="deduction">Review only</span></div>
    <div class="loc">L${c.line} · ${esc(languageOf(file))}</div><p>${esc(c.action)}</p></section>`).join("");
}

function typing(file) {
  if (["Rust","Go"].includes(languageOf(file))) return "Named function signatures are statically typed.";
  if (languageOf(file) === "JavaScript") return "Type annotations are not assessed in JavaScript.";
  return `${file.annotated} of ${file.functions} functions have explicit input and return annotations.`;
}

function reviewAdvice(file) {
  const instructions = {
    High: "Start with characterization tests. Work on one branch at a time and ask a maintainer to review the diff.",
    Guided: "Confirm the relevant tests and boundaries before editing. Review external effects and callers.",
    Routine: "Make a small change, run the relevant tests and review the diff before merging."
  };
  const rationale = file.reasons.map(esc).join(" · ");
  return context(file.priority+" priority", (rationale ? rationale+"<br>" : "")+instructions[file.priority]) +
    tests(file);
}

function detailsFor(file) {
  const list = entries => entries.map(esc).join("<br>") || "None resolved.";
  return reviewAdvice(file) + context("Possible external effects",file.effects.map(e=>`L${e.line} · ${esc(e.name)}`).join("<br>") || "No calls matched the watch list.") +
    context("Type annotations", typing(file)) +
    context("Local imports",list(file.imports)) + context("Imported by",list(file.dependents));
}

function delta(file) {
  const c = file.change;
  if (!c) return "";
  if (c.new) return "New file";
  if (!c.delta && c.previous === file.priority) return "";
  return `${c.delta>0?"+":""}${c.delta} points · ${esc(c.previous)} → ${esc(file.priority)}`;
}

function detail() {
  const file = state.selected;
  if (!file) {
    $("detail").innerHTML = '<p class="empty">Select a file to inspect its findings.</p>';
    return;
  }
  const tab = state.tab;
  const stat = (value,label) => `<div class="stat"><b>${value}</b>${label}</div>`;
  let body = file.findings.map(finding).join("") + checkNotes(file);
  if (!body) body = context("No structural findings","None of the configured thresholds were reached.");
  body += reviewAdvice(file);
  if (tab === "context") body = detailsFor(file);
  $("detail").innerHTML = `<div class="detail-head">
    <div class="row-between"><h2>${esc(file.path.split("/").pop())}</h2>${pill(file.priority)}</div>
    <div class="file-path">${esc(languageOf(file))} · ${esc(file.path)}</div>
    <div class="stats">${stat(file.score+'<span> / 100</span>',"Structure") }${stat(number(file.sloc),"Source lines")}${stat(number(file.functions),"Functions")}</div></div>
    <div class="tabs">
      <button data-tab="findings" aria-pressed="${tab==="findings"}">Findings (${totalFindings(file)})</button>
      <button data-tab="context" aria-pressed="${tab==="context"}">Review context</button>
    </div><div class="detail-body">${delta(file) ? `<div class="note">${delta(file)}</div>` : ""}${body}</div>`;
}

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
  if(sort) {
    state.direction=state.sort===sort ? -state.direction : sort==="findings" ? -1 : 1;
    state.sort=sort;
    refresh();
  }
});
reset();
