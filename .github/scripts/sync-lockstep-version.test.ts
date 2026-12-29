const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {
  syncLockstepVersion,
  verifyReleaseTag,
} = require("./sync-lockstep-version.ts");

interface TempRepoOptions {
  includeNodePackage?: boolean;
  nodeVersion?: string;
  nodeLockVersion?: string;
  nodeLockRootPkgVersion?: string;
}

function makeTempRepo({
  includeNodePackage = true,
  nodeVersion = "0.1.0",
  nodeLockVersion = nodeVersion,
  nodeLockRootPkgVersion = nodeLockVersion,
}: TempRepoOptions = {}): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vvoxd-lockstep-"));
  fs.writeFileSync(
    path.join(dir, "Cargo.toml"),
    `[package]\nname = "vvoxd"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nserde = { version = "1.0.230" }\n`,
  );
  fs.writeFileSync(
    path.join(dir, "Cargo.lock"),
    `[[package]]\nname = "other"\nversion = "0.1.0"\n\n[[package]]\nname = "vvoxd"\nversion = "0.1.0"\ndependencies = ["serde"]\n`,
  );
  if (includeNodePackage) {
    const pkgDir = path.join(dir, "packages", "n8n-nodes-vvoxd");
    fs.mkdirSync(pkgDir, { recursive: true });
    fs.writeFileSync(
      path.join(pkgDir, "package.json"),
      `${JSON.stringify({ name: "n8n-nodes-vvoxd", version: nodeVersion }, null, 2)}\n`,
    );
    fs.writeFileSync(
      path.join(pkgDir, "package-lock.json"),
      `${JSON.stringify(
        {
          name: "n8n-nodes-vvoxd",
          version: nodeLockVersion,
          lockfileVersion: 3,
          packages: {
            "": { name: "n8n-nodes-vvoxd", version: nodeLockRootPkgVersion },
          },
        },
        null,
        2,
      )}\n`,
    );
  }
  return dir;
}

test("syncLockstepVersion updates Cargo.toml, Cargo.lock (vvoxd only), package.json, and package-lock.json", () => {
  const dir = makeTempRepo();
  try {
    syncLockstepVersion("0.2.3", dir);
    const cargoToml = fs.readFileSync(path.join(dir, "Cargo.toml"), "utf8");
    assert.match(cargoToml, /version = "0\.2\.3"/);
    assert.match(cargoToml, /serde = \{ version = "1\.0\.230" \}/);

    const cargoLock = fs.readFileSync(path.join(dir, "Cargo.lock"), "utf8");
    assert.match(cargoLock, /name = "other"\nversion = "0\.1\.0"/);
    assert.match(cargoLock, /name = "vvoxd"\nversion = "0\.2\.3"/);

    const pkg = JSON.parse(
      fs.readFileSync(
        path.join(dir, "packages", "n8n-nodes-vvoxd", "package.json"),
        "utf8",
      ),
    ) as { version: string };
    assert.equal(pkg.version, "0.2.3");

    const lock = JSON.parse(
      fs.readFileSync(
        path.join(dir, "packages", "n8n-nodes-vvoxd", "package-lock.json"),
        "utf8",
      ),
    ) as { version: string; packages: Record<string, { version: string }> };
    assert.equal(lock.version, "0.2.3");
    assert.equal(lock.packages[""].version, "0.2.3");

    assert.equal(verifyReleaseTag("v0.2.3", dir), "0.2.3");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("syncLockstepVersion and verifyReleaseTag work before n8n package exists", () => {
  const dir = makeTempRepo({ includeNodePackage: false });
  try {
    syncLockstepVersion("0.1.1", dir);
    assert.equal(verifyReleaseTag("v0.1.1", dir), "0.1.1");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("rejects invalid semver and mismatched release tags", () => {
  const dir = makeTempRepo({ nodeVersion: "0.9.9" });
  try {
    assert.throws(() => syncLockstepVersion("v0.2.0", dir), /semver/i);
    assert.throws(() => syncLockstepVersion("invalid", dir), /semver/i);
    assert.throws(() => verifyReleaseTag("0.1.0", dir), /tag/i);
    assert.throws(() => verifyReleaseTag("v0.1.0", dir), /mismatch/i);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("verifyReleaseTag rejects package-lock.json version drift", () => {
  const topLevelDrift = makeTempRepo({
    nodeVersion: "0.1.0",
    nodeLockVersion: "0.0.9",
    nodeLockRootPkgVersion: "0.1.0",
  });
  const rootPkgDrift = makeTempRepo({
    nodeVersion: "0.1.0",
    nodeLockVersion: "0.1.0",
    nodeLockRootPkgVersion: "0.0.9",
  });
  try {
    assert.throws(
      () => verifyReleaseTag("v0.1.0", topLevelDrift),
      /package-lock\.json/,
    );
    assert.throws(
      () => verifyReleaseTag("v0.1.0", rootPkgDrift),
      /package-lock\.json/,
    );
  } finally {
    fs.rmSync(topLevelDrift, { recursive: true, force: true });
    fs.rmSync(rootPkgDrift, { recursive: true, force: true });
  }
});
