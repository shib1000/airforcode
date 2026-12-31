const {readFileSync} = require("node:fs");
const {join} = require("node:path");
const vm = require("node:vm");

// Exercise the trusted viewer with an in-memory document and the saved example data.
module.exports = function viewer(exclude = []) {
  const read = name => readFileSync(join(__dirname, "..", name), "utf8");
  const elements = new Map();
  function element(id) {
    if (!elements.has(id)) elements.set(id, {querySelectorAll: () => [], showModal() {}, close() {}});
    return elements.get(id);
  }
  const report = JSON.parse(read("reports/order-tracker.json"));
  report.scope = {languages: [], exclude};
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
  vm.runInContext(read("readiness/web/report.js") + read("readiness/web/viewer.js"), context);
  return {element, report, context, press: dataset => click({target: {closest: () => ({dataset})}}),
    exported: () => exported};
};
