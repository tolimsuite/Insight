import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const checkOnly = process.argv.includes('--check');
const repositoryRoot = new URL('../../', import.meta.url);

function workspaceVersion(cargoToml) {
  let inWorkspacePackage = false;
  for (const rawLine of cargoToml.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith('[')) {
      inWorkspacePackage = line === '[workspace.package]';
      continue;
    }
    if (!inWorkspacePackage) {
      continue;
    }
    const match = /^version\s*=\s*"([^"]+)"/.exec(line);
    if (match) {
      return match[1];
    }
  }
  throw new Error('Cargo.toml does not define [workspace.package].version');
}

const version = workspaceVersion(
  readFileSync(new URL('Cargo.toml', repositoryRoot), 'utf8')
);
const versionsFile = new URL('VERSIONS', repositoryRoot);
const current = readFileSync(versionsFile, 'utf8').trim();

if (current === version) {
  console.log(`VERSIONS is in sync with Cargo.toml: ${version}`);
} else if (checkOnly) {
  console.error(
    `VERSIONS (${current || '<empty>'}) does not match Cargo.toml [workspace.package].version (${version})`
  );
  process.exitCode = 1;
} else {
  writeFileSync(versionsFile, `${version}\n`);
  console.log(`Updated VERSIONS to ${version}`);
}

const contract = new URL(`api-docs/openapi/v3_0/apis_api_${version}.json`, repositoryRoot);
if (!existsSync(contract)) {
  console.error(`OpenAPI contract not found: ${fileURLToPath(contract)}`);
  process.exitCode = 1;
}
