import test from "node:test";
import assert from "node:assert/strict";
import { deliveryFee } from "./fees.ts";

test("includes an offer at its exact threshold", () => {
  const offers = [{ active: true, regions: ["west"], min: 1500, cents: 450 }];
  assert.equal(deliveryFee(offers, "west", 1500, false, false), 450);
});
