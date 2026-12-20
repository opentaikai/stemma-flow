import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'smol-toml';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const frontendDir = path.resolve(scriptDir, '..');
const repoRoot = path.resolve(frontendDir, '..');
const localesDir = path.join(repoRoot, 'locales');
const outputPath = path.join(frontendDir, 'src', 'lib', 'i18n', 'catalogs.json');

function flatten(value, prefix = '', out = {}) {
  for (const [key, child] of Object.entries(value)) {
    const fullKey = prefix ? `${prefix}.${key}` : key;
    if (child && typeof child === 'object' && !Array.isArray(child)) {
      flatten(child, fullKey, out);
    } else {
      out[fullKey] = String(child);
    }
  }
  return out;
}

const catalogs = {};
for (const file of fs.readdirSync(localesDir).sort()) {
  if (!file.endsWith('.toml')) continue;
  const code = file.slice(0, -'.toml'.length);
  const parsed = parse(fs.readFileSync(path.join(localesDir, file), 'utf8'));
  catalogs[code] = flatten(parsed);
}

fs.mkdirSync(path.dirname(outputPath), { recursive: true });
fs.writeFileSync(outputPath, `${JSON.stringify(catalogs, null, 2)}\n`);
console.log(`Generated ${path.relative(frontendDir, outputPath)} (${Object.keys(catalogs).length} locales)`);
