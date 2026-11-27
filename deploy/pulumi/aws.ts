import * as pulumi from "@pulumi/pulumi";
import * as aws from "@pulumi/aws";
import * as awsx from "@pulumi/awsx";
import * as eks from "@pulumi/eks";
import * as random from "@pulumi/random";
import * as k8s from "@pulumi/kubernetes";

export interface AwsArgs {
  namespace: string;
  vpcId?: string;
  privateSubnetIds?: string[];
  kubernetesVersion: string;
  publicAccessCidrs?: string[];
  minNodes: number;
  maxNodes: number;
}
export function provisionAws(name: string, args: AwsArgs) {
  if (Boolean(args.vpcId) !== Boolean(args.privateSubnetIds?.length))
    throw new Error(
      "Existing VPC requires vpcId and privateSubnetIds together",
    );
  if (args.privateSubnetIds && args.privateSubnetIds.length < 2)
    throw new Error("Use private subnets in at least two availability zones");
  const vpc = args.vpcId
    ? undefined
    : new awsx.ec2.Vpc(`${name}-vpc`, {
        cidrBlock: "10.64.0.0/16",
        numberOfAvailabilityZones: 2,
        natGateways: { strategy: "OnePerAz" },
        subnetSpecs: [
          { type: "Public", cidrMask: 24 },
          { type: "Private", cidrMask: 20 },
        ],
      });
  const vpcId: pulumi.Input<string> = args.vpcId ?? vpc!.vpcId;
  const subnets: pulumi.Input<string[]> =
    args.privateSubnetIds ?? vpc!.privateSubnetIds;
  const cluster = new eks.Cluster(`${name}-eks`, {
    vpcId,
    privateSubnetIds: subnets,
    version: args.kubernetesVersion,
    endpointPrivateAccess: true,
    endpointPublicAccess: Boolean(args.publicAccessCidrs?.length),
    publicAccessCidrs: args.publicAccessCidrs,
    createOidcProvider: true,
    skipDefaultNodeGroup: true,
    authenticationMode: eks.AuthenticationMode.Api,
    enabledClusterLogTypes: ["api", "audit", "authenticator"],
  });
  const nodes = new eks.ManagedNodeGroup(`${name}-nodes`, {
    cluster,
    subnetIds: subnets,
    nodeRole: cluster.instanceRoles.apply((roles) => roles[0]),
    instanceTypes: ["m7i.large"],
    scalingConfig: {
      minSize: args.minNodes,
      desiredSize: args.minNodes,
      maxSize: args.maxNodes,
    },
  });
  const provider = new k8s.Provider(`${name}-kubernetes`, {
    kubeconfig: cluster.kubeconfig,
  });
  const dbNetwork = new aws.ec2.SecurityGroup(`${name}-database`, {
    vpcId,
    description: "PostgreSQL from MDT worker security group only",
    ingress: [
      {
        protocol: "tcp",
        fromPort: 5432,
        toPort: 5432,
        securityGroups: [cluster.eksCluster.vpcConfig.clusterSecurityGroupId],
      },
    ],
    egress: [],
  });
  const dbSubnets = new aws.rds.SubnetGroup(`${name}-database`, {
    subnetIds: subnets,
  });
  const password = new random.RandomPassword(`${name}-database`, {
    length: 48,
    special: false,
  });
  const database = new aws.rds.Instance(
    `${name}-database`,
    {
      engine: "postgres",
      engineVersion: "17",
      instanceClass: "db.t4g.medium",
      allocatedStorage: 50,
      maxAllocatedStorage: 1000,
      storageType: "gp3",
      storageEncrypted: true,
      multiAz: true,
      publiclyAccessible: false,
      dbName: "mdt",
      username: "mdt",
      password: password.result,
      dbSubnetGroupName: dbSubnets.name,
      vpcSecurityGroupIds: [dbNetwork.id],
      backupRetentionPeriod: 7,
      copyTagsToSnapshot: true,
      deletionProtection: true,
      skipFinalSnapshot: false,
      finalSnapshotIdentifier: `${name}-final`,
    },
    { protect: true },
  );
  const bucket = new aws.s3.Bucket(
    `${name}-archive`,
    { forceDestroy: false },
    { protect: true },
  );
  const privateBucket = new aws.s3.BucketPublicAccessBlock(
    `${name}-archive-private`,
    {
      bucket: bucket.id,
      blockPublicAcls: true,
      blockPublicPolicy: true,
      ignorePublicAcls: true,
      restrictPublicBuckets: true,
    },
  );
  const versioning = new aws.s3.BucketVersioning(`${name}-archive-versions`, {
    bucket: bucket.id,
    versioningConfiguration: { status: "Enabled" },
  });
  const encryption = new aws.s3.BucketServerSideEncryptionConfiguration(
    `${name}-archive-encryption`,
    {
      bucket: bucket.id,
      rules: [
        { applyServerSideEncryptionByDefault: { sseAlgorithm: "AES256" } },
      ],
    },
  );
  const role = new aws.iam.Role(`${name}-archive-access`, {
    assumeRolePolicy: pulumi
      .all([cluster.oidcProviderArn, cluster.oidcProviderUrl])
      .apply(([arn, url]) =>
        JSON.stringify({
          Version: "2012-10-17",
          Statement: [
            {
              Effect: "Allow",
              Principal: { Federated: arn },
              Action: "sts:AssumeRoleWithWebIdentity",
              Condition: {
                StringEquals: {
                  [`${url.replace(/^https:\/\//, "")}:sub`]: `system:serviceaccount:${args.namespace}:mdt`,
                  [`${url.replace(/^https:\/\//, "")}:aud`]:
                    "sts.amazonaws.com",
                },
              },
            },
          ],
        }),
      ),
  });
  const policy = new aws.iam.RolePolicy(`${name}-archive-access`, {
    role: role.id,
    policy: bucket.arn.apply((arn) =>
      JSON.stringify({
        Version: "2012-10-17",
        Statement: [
          { Effect: "Allow", Action: ["s3:ListBucket"], Resource: arn },
          {
            Effect: "Allow",
            Action: ["s3:GetObject", "s3:PutObject"],
            Resource: `${arn}/*`,
          },
        ],
      }),
    ),
  });
  return {
    provider,
    cluster,
    database,
    bucket,
    storage: {
      MDT_DATABASE_URL: pulumi.secret(
        pulumi.interpolate`postgresql://mdt:${password.result}@${database.address}:5432/mdt?sslmode=require`,
      ),
      MDT_S3_BUCKET: bucket.bucket,
      MDT_S3_REGION: aws.getRegionOutput().name,
    },
    annotations: { "eks.amazonaws.com/role-arn": role.arn },
    dependencies: [nodes, privateBucket, versioning, encryption, policy],
  };
}
