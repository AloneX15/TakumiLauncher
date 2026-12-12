// Creates the Ed25519 key that signs launcher updates. Run it once:
//
//   node scripts/generate-update-key.mjs <folder outside the repository>
//
// The private key goes to <folder>/takumi-update-key.pem (never printed, never overwritten) and the public one to
// packages/update-engine/update-key.pub, which is compiled into the launcher. See docs/UPDATES.md.
import { generateKeyPairSync } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, relative, resolve, isAbsolute, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const publicFile = join(root, 'packages/update-engine/update-key.pub');

const folder = process.argv[2] && resolve(process.argv[2]);
if (!folder) {
  console.error('Usage: node scripts/generate-update-key.mjs <folder outside the repository>');
  process.exit(1);
}
const inside = relative(root, folder);
if (!inside.startsWith('..') && !isAbsolute(inside)) {
  console.error('Choose a folder outside the repository: the private key must never be committed.');
  process.exit(1);
}
const privateFile = join(folder, 'takumi-update-key.pem');
if (existsSync(privateFile)) {
  console.error(`${privateFile} already exists. Launchers already installed only trust that key: keep it.`);
  process.exit(1);
}

const { privateKey, publicKey } = generateKeyPairSync('ed25519');
// The last 32 bytes of the SPKI encoding are the raw public key, which is what the launcher compares with.
const raw = publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64');

mkdirSync(folder, { recursive: true });
writeFileSync(privateFile, privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600, flag: 'wx' });
// One key per line. An existing one stays, so launchers accept both while a key is being replaced.
const known = existsSync(publicFile) ? readFileSync(publicFile, 'utf8').split(/\s+/).filter(Boolean) : [];
writeFileSync(publicFile, [...known, raw].join('\n') + '\n');

console.log(`Private key: ${privateFile} (back it up; never commit or share it)`);
console.log(`Public key:  ${raw} (added to packages/update-engine/update-key.pub)`);
