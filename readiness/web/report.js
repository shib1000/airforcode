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

function metadata(files, summary) {
  const {project, created} = data;
  const names = new Set(files.map(languageOf));
  const language = names.size===1 ? esc(languageOf(files[0])) : "source";
  const date = new Date(created);
  const excluded = data.scope?.exclude || [];
  document.title = isSelfReport(project)
    ? "Readiness overview · AIR for Code" : project + " · AIR for Code";
  const label = data.source?.repo && data.source?.tag
    ? `${data.source.repo} · ${data.source.tag} · ${String(data.source.commit).slice(0, 8)}` : project;
  $("metadata").innerHTML = `<span>${icon("folder")}${esc(label)}</span>
    <span>${icon("code")}${number(files.length)} ${language} ${files.length===1?"file":"files"} · ${number(summary.sloc)} source lines</span>
    ${data.engine ? `<span>${esc(data.engine)}</span>` : ""}
    ${excluded.length ? `<button class="link" data-modal="exclusions">Excluded paths (${excluded.length})</button>` : ""}
    <span>${icon("clock")}${date.toLocaleString("en-US",{month:"short",day:"numeric",year:"numeric",hour:"numeric",minute:"2-digit"})}</span>`;
}

function notices(files) {
  $("notices").innerHTML = "";
  if (data.issues.length || !files.length) {
    const text = files.length ? `Partial scan · ${data.issues.length} skipped` : "Inconclusive · No application code scored";
    $("notices").innerHTML += `<div class="notice warn">${text}<button data-modal="issues">View details</button></div>`;
  }
  const c = data.comparison;
  if (c) $("notices").innerHTML += `<div class="notice">${c.matched} files compared · ${c.regressions.length} regressions · ${c.added} added · ${c.removed.length} missing<button data-modal="changes">View changes</button></div>`;
}

function overview() {
  const {signals} = data;
  const files = languageFiles();
  const summary = state.language ? data.languages[state.language] : data.summary;
  $("languages").innerHTML = languageButtons();
  metadata(files, summary);
  notices(files);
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
  evidence += paths ? `Linked tests are candidates only.<br>${paths}` : "No direct test or fallback match.";
  if (file.indirectTests?.length) {
    evidence += "<br>Indirect candidates through an index module (unscored)<br>" +
      file.indirectTests.map(esc).join("<br>");
  }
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
