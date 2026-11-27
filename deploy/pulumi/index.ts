import * as pulumi from "@pulumi/pulumi";
import * as k8s from "@pulumi/kubernetes";
import { deployApp } from "./app";
import { provisionAws } from "./aws";

const config = new pulumi.Config();
const target = config.get("target") ?? "existing";
if (!["existing", "aws"].includes(target))
  throw new Error("target must be existing or aws");
const namespace = config.get("namespace") ?? "mdt";
const image = config.require("image");
const replicas = config.getNumber("replicas") ?? 2;
const infrastructure =
  target === "aws"
    ? provisionAws(`mdt-${pulumi.getStack()}`, {
        namespace,
        vpcId: config.get("vpcId"),
        privateSubnetIds: config.getObject<string[]>("privateSubnetIds"),
        kubernetesVersion: config.require("kubernetesVersion"),
        publicAccessCidrs: config.getObject<string[]>("publicAccessCidrs"),
        minNodes: config.getNumber("minNodes") ?? 2,
        maxNodes: config.getNumber("maxNodes") ?? 6,
      })
    : undefined;
const provider =
  infrastructure?.provider ?? new k8s.Provider("mdt-existing", {}); // KUBECONFIG / current context
const app = deployApp("mdt", {
  provider,
  image,
  namespace,
  replicas,
  existingSecret: infrastructure ? undefined : config.require("existingSecret"),
  storage: infrastructure?.storage,
  serviceAccountAnnotations: infrastructure?.annotations,
  dependencies: infrastructure?.dependencies,
  env: infrastructure ? { MDT_PG_CA: "/app/rds-global-bundle.pem" } : {},
  autoscaling: config.getBoolean("autoscaling") ?? false,
  ingress: config.getObject("ingress"),
});
export const release = app.release.name;
export const archiveBucket = infrastructure?.bucket.bucket;
export const databaseHost = infrastructure?.database.address;
export const kubeconfig = infrastructure
  ? pulumi.secret(infrastructure.cluster.kubeconfig)
  : undefined;
