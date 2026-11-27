import { test } from "node:test";
import assert from "node:assert/strict";
import * as pulumi from "@pulumi/pulumi";
import { provisionAws } from "../aws";
const resources: pulumi.runtime.MockResourceArgs[] = [];
pulumi.runtime.setMocks(
  {
    newResource: (args) => {
      resources.push(args);
      const state: Record<string, unknown> = { ...args.inputs };
      if (args.type === "eks:index:Cluster")
        Object.assign(state, {
          kubeconfig: {
            apiVersion: "v1",
            clusters: [],
            contexts: [],
            users: [],
          },
          instanceRoles: [
            { name: "node-role", arn: "arn:aws:iam::123:role/node-role" },
          ],
          eksCluster: { vpcConfig: { clusterSecurityGroupId: "sg-nodes" } },
          oidcProviderArn: "arn:aws:iam::123:oidc-provider/issuer.example",
          oidcProviderUrl: "https://issuer.example",
        });
      if (args.type === "random:index/randomPassword:RandomPassword")
        state.result = "test-only-random-password";
      if (args.type === "aws:s3/bucket:Bucket")
        Object.assign(state, {
          arn: "arn:aws:s3:::test-archive",
          bucket: "test-archive",
        });
      if (args.type === "aws:rds/instance:Instance")
        state.address = "database.internal";
      return { id: `${args.name}-id`, state };
    },
    call: (args) =>
      args.token === "aws:index/getRegion:getRegion"
        ? { name: "us-west-2", region: "us-west-2" }
        : args.inputs,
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

test("AWS adapter isolates database/storage and grants scoped workload access", async () => {
  const stack = provisionAws("mdt-test", {
    namespace: "mdt",
    vpcId: "vpc-test",
    privateSubnetIds: ["subnet-a", "subnet-b"],
    kubernetesVersion: "1.34",
    minNodes: 2,
    maxNodes: 4,
  });
  await Promise.all(
    stack.dependencies.map((resource) => resolved(resource.urn)),
  );
  await resolved(stack.database.urn);
  const cluster = resources.find((r) => r.type === "eks:index:Cluster")!;
  assert.equal(cluster.inputs.endpointPrivateAccess, true);
  assert.equal(cluster.inputs.endpointPublicAccess, false);
  assert.deepEqual(cluster.inputs.privateSubnetIds, ["subnet-a", "subnet-b"]);
  const database = resources.find(
    (r) => r.type === "aws:rds/instance:Instance",
  )!;
  assert.equal(database.inputs.publiclyAccessible, false);
  assert.equal(database.inputs.multiAz, true);
  assert.equal(database.inputs.storageEncrypted, true);
  assert.equal(database.inputs.deletionProtection, true);
  const policy = JSON.parse(
    resources.find((r) => r.type === "aws:iam/rolePolicy:RolePolicy")!.inputs
      .policy,
  );
  assert.deepEqual(policy.Statement[1].Action, [
    "s3:GetObject",
    "s3:PutObject",
  ]);
  assert.equal(policy.Statement[1].Resource, "arn:aws:s3:::test-archive/*");
  const trust = JSON.parse(
    resources.find((r) => r.type === "aws:iam/role:Role")!.inputs
      .assumeRolePolicy,
  );
  assert.equal(
    trust.Statement[0].Condition.StringEquals["issuer.example:sub"],
    "system:serviceaccount:mdt:mdt",
  );
});
