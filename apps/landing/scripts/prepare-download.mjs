import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const root = fileURLToPath(new URL('../', import.meta.url));
const release = JSON.parse(await readFile(join(root, 'src/data/download.json'), 'utf8'));
if (release.available) {
  if (!/^MDT-[a-zA-Z0-9.-]+-macos-arm64\.zip$/.test(release.filename) || !/^[a-f0-9]{64}$/.test(release.sha256)) throw new Error('Invalid download manifest');
  const directory = join(root, 'public/downloads');
  await mkdir(directory, { recursive: true });
  execFileSync('gh', ['release', 'download', release.tag, '--repo', process.env.GITHUB_REPOSITORY || 'crs48/mdt', '--pattern', release.filename, '--dir', directory, '--clobber'], { stdio: 'inherit' });
  const bytes = await readFile(join(directory, release.filename));
  if (bytes.length !== release.bytes || createHash('sha256').update(bytes).digest('hex') !== release.sha256) throw new Error('Preview download did not match its published checksum');
  await writeFile(join(directory, 'checksums.txt'), `${release.sha256}  ${release.filename}\n`);
  console.log('Verified preview download for the public Pages artifact.');
}
