import { createServer } from "node:http";
import site from "./api/site.mjs";

const port = Number(process.env.PORT || 3000);
createServer(site).listen(port, process.env.HOST || "0.0.0.0", () => {
  console.log("MDT website listening on port", port);
});
