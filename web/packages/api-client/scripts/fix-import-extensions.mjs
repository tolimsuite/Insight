import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const directory = process.argv[2] ?? 'dist';

function collect(path) {
  return readdirSync(path, { withFileTypes: true }).flatMap((entry) => {
    const child = join(path, entry.name);
    return entry.isDirectory() ? collect(child) : [child];
  });
}

function resolveSpecifier(file, specifier) {
  if (/\.[a-z]+$/i.test(specifier)) {
    return specifier;
  }
  const target = join(dirname(file), specifier);
  if (existsSync(`${target}.js`)) {
    return `${specifier}.js`;
  }
  if (existsSync(join(target, 'index.js'))) {
    return `${specifier}/index.js`;
  }
  return `${specifier}.js`;
}

for (const file of collect(directory)) {
  if (!file.endsWith('.js')) {
    continue;
  }

  const source = readFileSync(file, 'utf8');
  const fixed = source
    .replace(/(from\s+)(["'])(\.{1,2}\/[^"']+)\2/g, (match, head, quote, specifier) => {
      const resolved = resolveSpecifier(file, specifier);
      return resolved === specifier ? match : `${head}${quote}${resolved}${quote}`;
    })
    .replace(/(import\()(["'])(\.{1,2}\/[^"']+)\2(\))/g, (match, head, quote, specifier, tail) => {
      const resolved = resolveSpecifier(file, specifier);
      return resolved === specifier ? match : `${head}${quote}${resolved}${quote}${tail}`;
    });
  if (fixed !== source) {
    writeFileSync(file, fixed);
  }
}
console.log(`Fixed relative import extensions in ${directory}`);
