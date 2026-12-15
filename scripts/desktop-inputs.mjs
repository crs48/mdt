import { spawnSync } from 'node:child_process';

// Git pathspecs shared by PR checks, release planning, notes and the final
// freshness check. Include files embedded via Rust include_str! and packaging.
export const desktopPaths = [
  'apps/desktop', 'index.html', 'public', 'vite.config.ts', 'tsconfig.json',
  'package.json', 'pnpm-lock.yaml', 'pnpm-workspace.yaml', '.npmrc', '.nvmrc',
  'Cargo.toml', 'Cargo.lock', '.cargo', 'rust-toolchain', 'rust-toolchain.toml', 'vendor',
  ':(glob)crates/*/src/**', ':(glob)crates/*/Cargo.toml', ':(glob)crates/*/build.rs',
  ':(exclude)crates/mdt-cli', ':(exclude)crates/mdt-lab',
  'apps/site', 'apps/web/src/verified-media.ts', 'apps/web/src/signature.ts',
  'algorithms/morning.edn', 'scripts/clip_captions.py',
  'scripts/build-desktop.sh', 'scripts/sign-macos.sh', 'apps/landing/src/data/downloads.json',
];

export function desktopChanged(base, head = 'HEAD') {
  const diff = spawnSync('git', ['diff', '--quiet', '--no-renames', base, head, '--', ...desktopPaths],
    { stdio: 'inherit' });
  if (diff.status === 0) return false;
  if (diff.status === 1) return true;
  throw diff.error ?? new Error('Could not compare desktop inputs');
}

if (import.meta.main) {
  console.log(desktopChanged(process.argv[2], process.argv[3]));
}
