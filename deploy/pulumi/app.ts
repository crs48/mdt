import * as pulumi from "@pulumi/pulumi";
import * as k8s from "@pulumi/kubernetes";
import * as path from "node:path";

export interface AppArgs {
  provider: k8s.Provider;
  image: string;
  namespace: string;
  replicas: number;
  existingSecret?: string;
  storage?: Record<string, pulumi.Input<string>>;
  serviceAccountAnnotations?: Record<string, pulumi.Input<string>>;
  env?: Record<string, string>;
  ingress?: {
    enabled: boolean;
    className: string;
    host: string;
    tlsSecret: string;
  };
  autoscaling?: boolean;
  dependencies?: pulumi.Resource[];
}
export function deployApp(name: string, args: AppArgs) {
  if (args.replicas < 1 || !Number.isInteger(args.replicas))
    throw new Error("replicas must be a positive integer");
  const digest = args.image.includes("@") ? args.image.split("@") : undefined;
  const colon = args.image.lastIndexOf(":");
  if (!digest && colon <= args.image.lastIndexOf("/"))
    throw new Error("Use a versioned image tag or digest");
  const image = digest
    ? { repository: digest[0], digest: digest[1] }
    : {
        repository: args.image.slice(0, colon),
        tag: args.image.slice(colon + 1),
      };
  if (!args.storage && !args.existingSecret)
    throw new Error("Supply existingSecret or storage credentials");
  const namespace = args.existingSecret
    ? undefined
    : new k8s.core.v1.Namespace(
        `${name}-namespace`,
        {
          metadata: { name: args.namespace },
        },
        { provider: args.provider },
      );
  const secret = args.storage
    ? new k8s.core.v1.Secret(
        `${name}-storage`,
        {
          metadata: { name: `${name}-storage`, namespace: args.namespace },
          stringData: pulumi.secret(args.storage),
        },
        { provider: args.provider, dependsOn: namespace ? [namespace] : [] },
      )
    : undefined;
  if (!secret && !args.existingSecret)
    throw new Error("Supply existingSecret or storage credentials");
  const release = new k8s.helm.v3.Release(
    name,
    {
      name,
      namespace: args.namespace,
      chart: path.resolve(__dirname, "../helm/mdt"),
      timeout: 600,
      atomic: true,
      values: {
        image,
        replicas: args.replicas,
        existingSecret: secret ? secret.metadata.name : args.existingSecret,
        serviceAccount: { annotations: args.serviceAccountAnnotations ?? {} },
        env: { MDT_WRITES_PER_MINUTE: "1200", ...args.env },
        ...(args.ingress ? { ingress: args.ingress } : {}),
        autoscaling: {
          enabled: args.autoscaling ?? false,
          minReplicas: args.replicas,
          maxReplicas: Math.max(10, args.replicas),
        },
      },
    },
    {
      provider: args.provider,
      dependsOn: [
        ...(namespace ? [namespace] : []),
        ...(secret ? [secret] : []),
        ...(args.dependencies ?? []),
      ],
    },
  );
  return { namespace, release };
}
