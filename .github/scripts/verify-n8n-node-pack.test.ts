const test = require("node:test");
const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const path = require("node:path");
const { verifyPackFiles, runCli } = require("./verify-n8n-node-pack.ts");

const SCRIPT_PATH = path.join(__dirname, "verify-n8n-node-pack.ts");

function makePackJson(paths: string[]): string {
  return JSON.stringify([
    {
      name: "n8n-nodes-vvoxd",
      version: "0.1.0",
      files: paths.map((filePath) => ({ path: filePath })),
    },
  ]);
}

const VALID_PATHS = [
  "package.json",
  "README.md",
  "dist/credentials/VvoxdApi.credentials.js",
  "dist/credentials/VvoxdApi.credentials.d.ts",
  "dist/credentials/VvoxdApi.credentials.js.map",
  "dist/credentials/vvoxd.svg",
  "dist/nodes/Vvoxd/Vvoxd.node.js",
  "dist/nodes/Vvoxd/Vvoxd.node.d.ts",
  "dist/nodes/Vvoxd/Vvoxd.node.js.map",
  "dist/nodes/Vvoxd/helpers.js",
  "dist/nodes/Vvoxd/helpers.d.ts",
  "dist/nodes/Vvoxd/helpers.js.map",
  "dist/nodes/Vvoxd/vvoxd.svg",
];

test("verifyPackFiles accepts expected publishable files and optional LICENSE", () => {
  const result = verifyPackFiles(makePackJson([...VALID_PATHS, "LICENSE"]));
  assert.equal(result.length, VALID_PATHS.length + 1);
});

test("verifyPackFiles rejects unexpected files, path traversal, and test artifacts", () => {
  assert.throws(
    () =>
      verifyPackFiles(
        makePackJson([...VALID_PATHS, "nodes/Vvoxd/Vvoxd.node.ts"]),
      ),
    /unexpected file/i,
  );
  assert.throws(
    () =>
      verifyPackFiles(makePackJson([...VALID_PATHS, "test/vvoxd.test.mjs"])),
    /unexpected file/i,
  );
  assert.throws(
    () => verifyPackFiles(makePackJson([...VALID_PATHS, "dist/../secret.txt"])),
    /unexpected file/i,
  );
  assert.throws(
    () =>
      verifyPackFiles(
        makePackJson([...VALID_PATHS, "dist/nodes/Vvoxd/helpers.test.js"]),
      ),
    /unexpected file/i,
  );
});

test("verifyPackFiles rejects missing required runtime files", () => {
  const withoutNode = VALID_PATHS.filter(
    (p) => p !== "dist/nodes/Vvoxd/Vvoxd.node.js",
  );
  assert.throws(
    () => verifyPackFiles(makePackJson(withoutNode)),
    /missing required file.*Vvoxd\.node\.js/i,
  );

  const withoutIcon = VALID_PATHS.filter(
    (p) => p !== "dist/nodes/Vvoxd/vvoxd.svg",
  );
  assert.throws(
    () => verifyPackFiles(makePackJson(withoutIcon)),
    /missing required file.*vvoxd\.svg/i,
  );
});

test("verifyPackFiles rejects malformed pack JSON and invalid file entries", () => {
  assert.throws(() => verifyPackFiles("{}"), /single-element array/i);
  assert.throws(() => verifyPackFiles("[]"), /single-element array/i);
  assert.throws(
    () => verifyPackFiles(JSON.stringify([{ files: [] }])),
    /non-empty files/i,
  );
  assert.throws(
    () => verifyPackFiles(JSON.stringify([{ files: [{ path: "" }] }])),
    /invalid file entry/i,
  );
});

test("runCli and subprocess exit 0 on valid input and non-zero on failure", () => {
  const message = runCli(makePackJson(VALID_PATHS));
  assert.match(message, /Verified 13 publishable files/);

  const ok = spawnSync(process.execPath, [SCRIPT_PATH], {
    input: makePackJson(VALID_PATHS),
    encoding: "utf8",
  });
  assert.equal(ok.status, 0);
  assert.match(ok.stdout, /Verified 13 publishable files/);

  const fail = spawnSync(process.execPath, [SCRIPT_PATH], {
    input: makePackJson(["package.json"]),
    encoding: "utf8",
  });
  assert.notEqual(fail.status, 0);
  assert.match(fail.stderr, /Missing required file/);
});
