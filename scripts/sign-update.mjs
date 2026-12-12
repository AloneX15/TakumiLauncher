// Writes takumi-update.json, the signed list of installers the launcher checks before updating itself:
//
//   TAKUMI_UPDATE_KEY="$(cat takumi-update-key.pem)" node scripts/sign-update.mjs <version> <folder with the installers>
//
// Used by .github/workflows/release.yml. The format is read by packages/update-engine (see docs/UPDATES.md).
import { createHash, createPrivateKey, createPublicKey, sign } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const fail = (message) => {
  console.error(`${process.env.GITHUB_ACTIONS ? '::error::' : ''}${message}`);
  process.exit(1);
};

const [version, folder] = process.argv.slice(2);
if (!version || !folder) fail('Usage: node scripts/sign-update.mjs <version> <folder with the installers>');
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) fail(`Invalid version: ${version}`);
const pem = process.env.TAKUMI_UPDATE_KEY?.trim();
if (!pem) {
  fail('TAKUMI_UPDATE_KEY is not set: without it launchers could not update themselves to this release (docs/UPDATES.md).');
}

let key;
try {
  key = createPrivateKey(pem);
} catch {
  fail('TAKUMI_UPDATE_KEY is not a valid PEM private key.');
}
if (key.asymmetricKeyType !== 'ed25519') fail('TAKUMI_UPDATE_KEY must be an Ed25519 key.');

// Signing with a key the launcher does not know would leave every player without in-app updates.
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const trusted = process.env.TAKUMI_UPDATE_PUBKEY || readFileSync(join(root, 'packages/update-engine/update-key.pub'), 'utf8');
const own = createPublicKey(key).export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64');
if (!trusted.split(/\s+/).includes(own)) {
  fail('TAKUMI_UPDATE_KEY does not match packages/update-engine/update-key.pub.');
}

const KINDS = [
  { suffix: '-setup.exe', platform: 'windows', kind: 'setup' },
  { suffix: '.dmg', platform: 'macos', kind: 'dmg' },
  { suffix: '.AppImage', platform: 'linux', kind: 'appimage' },
];
const names = readdirSync(folder);
const files = KINDS.flatMap(({ suffix, platform, kind }) => {
  const matches = names.filter((name) => name.endsWith(suffix));
  if (matches.length > 1) fail(`More than one *${suffix} in ${folder}.`);
  return matches.map((name) => {
    const data = readFileSync(join(folder, name));
    return { platform, kind, sha256: createHash('sha256').update(data).digest('hex'), size: data.length };
  });
});
if (!files.length) fail(`No installers in ${folder}.`);

// The signature covers these exact bytes, so they travel as a string and are parsed only once verified.
const release = JSON.stringify({ format: 1, product: 'takumi-launcher', version, files });
const signature = sign(null, Buffer.from(release), key).toString('base64');
writeFileSync(join(folder, 'takumi-update.json'), JSON.stringify({ release, signature }) + '\n');
console.log(`takumi-update.json: ${version}, ${files.map((f) => `${f.platform}/${f.kind}`).join(', ')}`);
