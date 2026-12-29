const fs = require("node:fs");

const ALLOWED_ROOT_FILES = new Set(["package.json", "README.md", "LICENSE"]);
const REQUIRED_PACK_FILES = [
  "package.json",
  "README.md",
  "dist/credentials/VvoxdApi.credentials.js",
  "dist/credentials/vvoxd.svg",
  "dist/nodes/Vvoxd/Vvoxd.node.js",
  "dist/nodes/Vvoxd/helpers.js",
  "dist/nodes/Vvoxd/vvoxd.svg",
];
const TEST_ARTIFACT_PATTERN = /\.test\.(?:[cm]?js|d\.[cm]?ts|ts)(?:\.map)?$/;

function isAllowedPackPath(filePath) {
  if (ALLOWED_ROOT_FILES.has(filePath)) {
    return true;
  }
  if (!filePath.startsWith("dist/")) {
    return false;
  }
  const segments = filePath.split("/");
  if (segments.includes("..")) {
    return false;
  }
  return !TEST_ARTIFACT_PATTERN.test(filePath);
}

function verifyPackFiles(packJson) {
  const parsed = JSON.parse(packJson);
  if (!Array.isArray(parsed) || parsed.length !== 1) {
    throw new Error(
      "Expected npm pack --dry-run --json output to be a single-element array",
    );
  }
  const files = parsed[0]?.files;
  if (!Array.isArray(files) || files.length === 0) {
    throw new Error(
      "Expected npm pack --dry-run --json output to contain a non-empty files array",
    );
  }

  const paths = files.map((entry) => {
    if (!entry || typeof entry.path !== "string" || entry.path.length === 0) {
      throw new Error("Invalid file entry in npm pack --dry-run --json output");
    }
    return entry.path;
  });

  const unexpected = paths.filter((filePath) => !isAllowedPackPath(filePath));
  if (unexpected.length > 0) {
    throw new Error(
      `Unexpected file(s) in publishable tarball: ${unexpected.join(", ")}`,
    );
  }

  const pathSet = new Set(paths);
  for (const required of REQUIRED_PACK_FILES) {
    if (!pathSet.has(required)) {
      throw new Error(
        `Missing required file in publishable tarball: ${required}`,
      );
    }
  }

  return paths;
}

function runCli(stdinText) {
  const raw = stdinText ?? fs.readFileSync(0, "utf8");
  const verifiedPaths = verifyPackFiles(raw);
  return `Verified ${verifiedPaths.length} publishable files`;
}

if (require.main === module) {
  try {
    console.log(runCli());
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  }
}

module.exports = {
  verifyPackFiles,
  runCli,
};
