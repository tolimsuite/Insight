import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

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

const repositoryRoot = new URL('../../../../', import.meta.url);
const version = readFileSync(new URL('VERSIONS', repositoryRoot), 'utf8').trim();
if (!version) {
  throw new Error('VERSIONS is empty');
}
const cargoVersion = workspaceVersion(
  readFileSync(new URL('Cargo.toml', repositoryRoot), 'utf8'),
);
if (version !== cargoVersion) {
  throw new Error(
    `VERSIONS (${version}) does not match Cargo.toml [workspace.package].version (${cargoVersion})`,
  );
}
const documentUrl = new URL(`api-docs/openapi/v3_0/apis_api_${version}.json`, repositoryRoot);
if (!existsSync(documentUrl)) {
  throw new Error(`OpenAPI contract not found: ${fileURLToPath(documentUrl)}`);
}
console.log(fileURLToPath(documentUrl));
