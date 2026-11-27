import { test } from "node:test";
import assert from "node:assert/strict";
import * as pulumi from "@pulumi/pulumi";
import * as k8s from "@pulumi/kubernetes";
import { deployApp } from "../app";
import { provisionAws } from "../aws";
const resources: pulumi.runtime.MockResourceArgs[] = [];
pulumi.runtime.setMocks(
  {
    newResource: (args) => {
      resources.push(args);
      return {
        id: `${args.name}-id`,
        state: {
          ...args.inputs,
          metadata: {
            ...args.inputs.metadata,
            name: args.inputs.metadata?.name ?? args.name,
          },
        },
      };
    },
    call: (args) => args.inputs,
  },
  "mdt-hosting",
  "test",
  false,
);
const resolved = <T>(value: pulumi.Output<T>): Promise<T> =>
  new Promise((resolve) =>
    value.apply((value) => {
      resolve(value);
      return value;
    }),
  );
test("existing-cluster deployment uses shared secret, immutable image and bounded replicas", async () => {
  const provider = new k8s.Provider("test", {});
  const app = deployApp("mdt", {
    provider,
    namespace: "mdt-test",
    image: `registry.example/mdt@sha256:${"a".repeat(64)}`,
    replicas: 3,
    existingSecret: "mdt-storage",
  });
  await resolved(app.release.urn);
  const release = resources.find(
    (r) => r.type === "kubernetes:helm.sh/v3:Release",
  )!;
  assert.equal(release.inputs.values.existingSecret, "mdt-storage");
  assert.equal(release.inputs.values.replicas, 3);
  assert.equal(release.inputs.values.image.digest, `sha256:${"a".repeat(64)}`);
  assert.equal(release.inputs.atomic, true);
  assert.equal(
    resources.filter((r) => r.type === "kubernetes:core/v1:Secret").length,
    0,
  );
});
test("invalid image, replicas and partial VPC configuration fail before provisioning", () => {
  const provider = new k8s.Provider("invalid", {});
  assert.throws(
    () =>
      deployApp("bad", {
        provider,
        namespace: "mdt",
        image: "unversioned",
        replicas: 1,
        existingSecret: "storage",
      }),
    /versioned/,
  );
  assert.throws(
    () =>
      deployApp("bad", {
        provider,
        namespace: "mdt",
        image: "mdt:v1",
        replicas: 0,
        existingSecret: "storage",
      }),
    /positive/,
  );
  assert.throws(
    () =>
      provisionAws("bad", {
        namespace: "mdt",
        vpcId: "vpc-123",
        kubernetesVersion: "1.34",
        minNodes: 2,
        maxNodes: 4,
      }),
    /together/,
  );
});
