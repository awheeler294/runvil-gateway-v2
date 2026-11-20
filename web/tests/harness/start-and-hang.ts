// For the harness's own test of an interrupted run: starts a Gateway as a
// browser test does, prints the Gateway's process id and test folder, then
// waits until it is killed (as a test runner can be, mid-test).

import { startGateway } from "./gateway.ts";

const gateway = await startGateway("harness_interrupted_runner");
console.log(JSON.stringify({ pid: gateway.pid, root: gateway.root }));
setInterval(() => {}, 1_000_000);
