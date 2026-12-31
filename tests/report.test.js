const {test} = require("node:test");
const assert = require("node:assert/strict");
const viewer = require("./viewer-fixture.js");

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
