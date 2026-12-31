const {test} = require("node:test");
const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const {join} = require("node:path");
const vm = require("node:vm");

// Exercise the trusted viewer with an in-memory document and the saved example data.
function viewer() {
  const read = name => readFileSync(join(__dirname, "..", name), "utf8");
  const elements = new Map();
  function element(id) {
    if (!elements.has(id)) elements.set(id, {querySelectorAll: () => [], close() {}});
    return elements.get(id);
  }
  const report = JSON.parse(read("reports/order-tracker.json"));
  element("report").textContent = JSON.stringify(report);
  let click;
  let exported;
  const document = {
    getElementById: element,
    querySelectorAll: () => [],
    addEventListener: (event, fn) => { if (event === "click") click = fn; },
    createElement: () => ({click() {}}),
  };
  const context = vm.createContext({
    document, Blob, setTimeout() {},
    URL: { createObjectURL(blob) { exported = blob; return "blob:example"; } },
  });
  vm.runInContext(read("readiness/web/report.js"), context);
  return {element, report, context, press: dataset => click({target: {closest: () => ({dataset})}}),
    exported: () => exported};
}

test("filter and sort the visible files without dropping anything from JSON export", async () => {
  const {element, report, press, exported} = viewer();
  press({priority: "High"});
  assert.equal(element("fileCount").textContent, String(report.summary.counts.High));
  press({priority: "High"});
  press({sort: "score"});
  press({sort: "score"});
  assert.match(element("detail").innerHTML, /100<span>/);
  element("query").value = "fees.ts";
  element("query").oninput();
  assert.equal(element("fileCount").textContent, "1");
  element("export").onclick();
  assert.deepEqual(JSON.parse(await exported().text()), report);
});

test("reject a tampered readiness score and keep the displayed report", async () => {
  const {element, report, context} = viewer();
  const initial = element("readiness").innerHTML;
  report.readiness.ai.score += 1;
  element("upload").files = [{text: async () => JSON.stringify(report)}];
  await context.load();
  assert.match(element("problem").textContent, /same version/);
  assert.equal(element("readiness").innerHTML, initial);
});
