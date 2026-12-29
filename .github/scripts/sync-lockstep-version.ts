const fs = require("node:fs");
const path = require("node:path");

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const NODE_PACKAGE_DIR = path.join("packages", "n8n-nodes-vvoxd");

interface PackageJson {
  version?: string;
}

interface PackageLockJson {
  version?: string;
  packages?: Record<string, { version?: string } | undefined>;
}

function assertSemver(version: unknown): asserts version is string {
  if (typeof version !== "string" || !SEMVER_RE.test(version)) {
    throw new Error(`Invalid SemVer version: ${version}`);
  }
}

function updateCargoToml(content: string, newVersion: string): string {
  const pkgSectionRe = /(\[package\][\s\S]*?^version\s*=\s*")([^"]+)(")/m;
  if (!pkgSectionRe.test(content)) {
    throw new Error("Could not find [package] version in Cargo.toml");
  }
  return content.replace(pkgSectionRe, `$1${newVersion}$3`);
}

function readCargoTomlVersion(content: string): string {
  const match = content.match(/\[package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
  if (!match) {
    throw new Error("Could not read [package] version from Cargo.toml");
  }
  return match[1];
}

function updateCargoLock(content: string, newVersion: string): string {
  const vvoxdRe =
    /(\[\[package\]\]\s+name\s*=\s*"vvoxd"\s+version\s*=\s*")([^"]+)(")/;
  if (!vvoxdRe.test(content)) {
    throw new Error("Could not find vvoxd package version in Cargo.lock");
  }
  return content.replace(vvoxdRe, `$1${newVersion}$3`);
}

function readCargoLockVersion(content: string): string {
  const match = content.match(
    /\[\[package\]\]\s+name\s*=\s*"vvoxd"\s+version\s*=\s*"([^"]+)"/,
  );
  if (!match) {
    throw new Error("Could not read vvoxd package version from Cargo.lock");
  }
  return match[1];
}

function syncLockstepVersion(
  newVersion: unknown,
  rootDir: string = process.cwd(),
): void {
  assertSemver(newVersion);

  const cargoTomlPath = path.join(rootDir, "Cargo.toml");
  const cargoLockPath = path.join(rootDir, "Cargo.lock");
  fs.writeFileSync(
    cargoTomlPath,
    updateCargoToml(fs.readFileSync(cargoTomlPath, "utf8"), newVersion),
  );
  fs.writeFileSync(
    cargoLockPath,
    updateCargoLock(fs.readFileSync(cargoLockPath, "utf8"), newVersion),
  );

  const pkgJsonPath = path.join(rootDir, NODE_PACKAGE_DIR, "package.json");
  if (fs.existsSync(pkgJsonPath)) {
    const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, "utf8")) as PackageJson;
    pkg.version = newVersion;
    fs.writeFileSync(pkgJsonPath, `${JSON.stringify(pkg, null, 2)}\n`);
  }

  const pkgLockPath = path.join(rootDir, NODE_PACKAGE_DIR, "package-lock.json");
  if (fs.existsSync(pkgLockPath)) {
    const lock = JSON.parse(
      fs.readFileSync(pkgLockPath, "utf8"),
    ) as PackageLockJson;
    lock.version = newVersion;
    if (lock.packages?.[""]) {
      lock.packages[""].version = newVersion;
    }
    fs.writeFileSync(pkgLockPath, `${JSON.stringify(lock, null, 2)}\n`);
  }
}

function verifyReleaseTag(
  tagName: unknown,
  rootDir: string = process.cwd(),
): string {
  if (typeof tagName !== "string" || !tagName.startsWith("v")) {
    throw new Error(`Release tag must start with 'v': ${tagName}`);
  }
  const expected = tagName.slice(1);
  assertSemver(expected);

  const checks: [string, string | undefined][] = [
    [
      "Cargo.toml",
      readCargoTomlVersion(
        fs.readFileSync(path.join(rootDir, "Cargo.toml"), "utf8"),
      ),
    ],
    [
      "Cargo.lock",
      readCargoLockVersion(
        fs.readFileSync(path.join(rootDir, "Cargo.lock"), "utf8"),
      ),
    ],
  ];

  const pkgJsonPath = path.join(rootDir, NODE_PACKAGE_DIR, "package.json");
  if (fs.existsSync(pkgJsonPath)) {
    const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, "utf8")) as PackageJson;
    checks.push([path.join(NODE_PACKAGE_DIR, "package.json"), pkg.version]);
  }

  const pkgLockPath = path.join(rootDir, NODE_PACKAGE_DIR, "package-lock.json");
  if (fs.existsSync(pkgLockPath)) {
    const lock = JSON.parse(
      fs.readFileSync(pkgLockPath, "utf8"),
    ) as PackageLockJson;
    checks.push([
      path.join(NODE_PACKAGE_DIR, "package-lock.json"),
      lock.version,
    ]);
    if (lock.packages?.[""]) {
      checks.push([
        `${path.join(NODE_PACKAGE_DIR, "package-lock.json")} (packages[""])`,
        lock.packages[""].version,
      ]);
    }
  }

  const mismatches = checks.filter(([, actual]) => actual !== expected);
  if (mismatches.length > 0) {
    const details = mismatches
      .map(([file, actual]) => `${file}=${actual}`)
      .join(", ");
    throw new Error(
      `Version mismatch against tag ${tagName} (expected ${expected}): ${details}`,
    );
  }
  return expected;
}

if (require.main === module) {
  const [command, value] = process.argv.slice(2);
  if (command === "sync" && value) {
    syncLockstepVersion(value);
  } else if (command === "verify" && value) {
    verifyReleaseTag(value);
  } else {
    console.error(
      "Usage: node sync-lockstep-version.ts <sync|verify> <version-or-tag>",
    );
    process.exit(1);
  }
}

module.exports = {
  syncLockstepVersion,
  verifyReleaseTag,
};
