const {test} = require("node:test");
const assert = require("node:assert/strict");
const viewer = require("./viewer-fixture.js");

test("reject a tampered readiness score and keep the displayed report", async () => {
  const {element, report, context} = viewer();
  const initial = element("readiness").innerHTML;
  report.readiness.ai.score += 1;
  element("upload").files = [{text: async () => JSON.stringify(report)}];
  await context.load();
  assert.match(element("problem").textContent, /same version/);
  assert.equal(element("readiness").innerHTML, initial);
});

test("show the exact excluded paths as text and omit the control for unfiltered scans", () => {
  const {element, press} = viewer(["examples", "src/<sample>"]);
  assert.match(element("metadata").innerHTML, /Excluded paths \(2\)/);
  press({modal: "exclusions"});
  assert.match(element("dialogBody").innerHTML, /examples/);
  assert.match(element("dialogBody").innerHTML, /src\/&lt;sample&gt;/);
  assert.doesNotMatch(viewer().element("metadata").innerHTML, /Excluded paths/);
});
