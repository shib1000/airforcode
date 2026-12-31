import test from "node:test";
import assert from "node:assert/strict";
import { pending } from "./events.js";

test("filters pending orders", () => {
  const open = { id: 1, status: "pending" };
  assert.deepEqual(pending([{ id: 2, status: "shipped" }, open]), [open]);
});
