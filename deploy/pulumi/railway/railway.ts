import {
  bucket,
  defineRailway,
  image,
  postgres,
  project,
  ref,
  service,
  volume,
} from "railway/iac";

export default defineRailway(() => {
  const tier = process.env.MDT_HOSTING_TIER ?? "personal";
  const container = process.env.MDT_IMAGE;
  if (!container)
    throw new Error("Set MDT_IMAGE to the published versioned image or digest");
  if (!["personal", "community"].includes(tier))
    throw new Error("MDT_HOSTING_TIER must be personal or community");
  const common = {
    source: image(container),
    healthcheck: "/ready",
    healthcheckTimeout: 120,
    deploy: {
      restartPolicyType: "ON_FAILURE" as const,
      restartPolicyMaxRetries: 5,
      drainingSeconds: 120,
    },
  };
  if (tier === "personal") {
    const disk = volume("mdt-data", { sizeMB: 4096 });
    const tracker = service("mdt", {
      ...common,
      replicas: 1,
      env: { MDT_TRACKER_DATA: "/data/mdt" },
      volumeMounts: { "/data/mdt": disk },
    });
    return project("mdt", { resources: [disk, tracker] });
  }
  const db = postgres("mdt-postgres");
  const archive = bucket("mdt-archive", { region: "sjc" });
  const tracker = service("mdt", {
    ...common,
    replicas: 2,
    env: {
      MDT_DATABASE_URL: db.env.DATABASE_URL,
      // Railway's private database transport; no public database proxy is created.
      MDT_PG_TLS: "disable",
      MDT_S3_BUCKET: ref(archive, "BUCKET"),
      MDT_S3_ENDPOINT: ref(archive, "ENDPOINT"),
      MDT_S3_REGION: ref(archive, "REGION"),
      MDT_S3_VIRTUAL_HOSTED: "true",
      AWS_ACCESS_KEY_ID: ref(archive, "ACCESS_KEY_ID"),
      AWS_SECRET_ACCESS_KEY: ref(archive, "SECRET_ACCESS_KEY"),
      MDT_WRITES_PER_MINUTE: "1200",
    },
  });
  return project("mdt", { resources: [db, archive, tracker] });
});
