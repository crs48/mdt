import { test } from "node:test";
import assert from "node:assert/strict";
import { createRailwayContext, project } from "railway/iac";
import program from "../railway/railway";

test("Railway personal owns one volume; community replicas share database and private bucket", async () => {
  process.env.MDT_IMAGE = `registry.example/mdt@sha256:${"a".repeat(64)}`;
  for (const tier of ["personal", "community"]) {
    process.env.MDT_HOSTING_TIER = tier;
    const definition = await program(
      createRailwayContext({ environment: "test" }),
      project,
    );
    const nodes = (definition.resources ?? []).flat();
    const api = nodes.find((n) => n.type === "service")!;
    if (tier === "personal") {
      assert.equal(nodes.filter((n) => n.type === "volume").length, 1);
      assert.equal(nodes.filter((n) => n.type === "database").length, 0);
    } else {
      assert.equal(nodes.filter((n) => n.type === "volume").length, 0);
      assert.equal(nodes.filter((n) => n.type === "database").length, 1);
      assert.equal(nodes.filter((n) => n.type === "bucket").length, 1);
    }
    assert.ok(api);
    assert.ok(!JSON.stringify(definition).includes("replace-with-secret"));
  }
  delete process.env.MDT_HOSTING_TIER;
  delete process.env.MDT_IMAGE;
});
