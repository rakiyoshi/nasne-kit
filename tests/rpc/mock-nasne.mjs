// Browser integration tests use only this synthetic loopback device.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";

const fixture = (name) => readFileSync(new URL(`../fixtures/status/${name}.json`, import.meta.url), "utf8");
const replies = new Map([
  ["/status/boxNameGet", fixture("box-name")],
  ["/status/boxStatusListGet", fixture("box-status")],
  ["/status/HDDListGet", fixture("hdd-list")],
  ["/status/HDDInfoGet?id=7", fixture("hdd-info").replace("1000000000000", "18446744073709551615")],
  ["/status/HDDInfoGet?id=0", '{"errorcode":0,"HDD":{"id":0,"usedVolumeSize":0}}'],
]);

createServer((request, response) => {
  const body = request.method === "GET" ? replies.get(request.url) : undefined;
  response.writeHead(body ? 200 : 404, { "content-type": "application/json" });
  response.end(body ?? '{"errorcode":1}');
}).listen(64211, "127.0.0.1");
