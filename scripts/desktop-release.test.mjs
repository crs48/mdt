import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { desktopPaths } from './desktop-inputs.mjs';
import { planRelease } from './desktop-release.mjs';

function plan(...messages) {
  const commits = messages.map((message, i) => ({ sha: String(i + 1).padEnd(40, '0'), message }));
  return planRelease({ previousTag: 'v0.1.13', commits });
}

test('fixes, improvements and untyped subjects share one patch bump', () => {
  const { version, notes } = plan('fix(ui): restore replies', 'perf: speed up search', 'Refresh screenshots');
  assert.equal(version, '0.1.14');
  assert.match(notes, /Fixes[\s\S]*restore replies/i);
  assert.match(notes, /Improvements[\s\S]*speed up search/i);
  assert.match(notes, /Refresh screenshots/i);
  assert.doesNotMatch(notes, /Breaking changes|New features|\[!WARNING\]/);
});

test('features from a merged branch reset the patch once, even alongside fixes', () => {
  const { version, notes } = plan(
    'Merge pull request #42 from crs48/calls', 'fix: show dates',
    'feat(calls): add captions', 'feat: save drafts',
  );
  assert.equal(version, '0.2.0');
  assert.match(notes, /New features[\s\S]*add captions/i);
  assert.match(notes, /save drafts/i);
  assert.match(notes, /Fixes[\s\S]*show dates/i);
  assert.doesNotMatch(notes, /Merge pull request|\[!WARNING\]/);
});

for (const prefix of ['feat!', 'fix(api)!', 'refactor(storage)!']) {
  test(`${prefix} flags a breaking change even without migration instructions`, () => {
    const { version, notes } = plan(`${prefix}: replace legacy IDs`);
    assert.equal(version, '0.2.0');
    assert.match(notes, /\[!WARNING\]/);
    assert.match(notes, /Breaking changes[\s\S]*replace legacy IDs/i);
    assert.doesNotMatch(notes, /New features|Fixes|Improvements/);
  });
}

for (const marker of ['BREAKING CHANGE', 'BREAKING-CHANGE']) {
  test(`${marker} promotes a patch and preserves migration steps`, () => {
    const { version, notes } = plan(`fix: remove legacy imports\n\n${marker}: Export your library before upgrading.`);
    assert.equal(version, '0.2.0');
    assert.match(notes, /\[!WARNING\]/);
    assert.match(notes, /Breaking changes[\s\S]*Export your library before upgrading/i);
  });
}

test('breaking changes take precedence over ordinary features and stay pre-1.0', () => {
  const { version, notes } = planRelease({
    previousTag: 'v0.99.8',
    commits: [
      { sha: 'a'.repeat(40), message: 'feat: add bookmarks' },
      { sha: 'b'.repeat(40), message: 'chore!: retire the legacy API' },
    ],
  });
  assert.equal(version, '0.100.0');
  assert.match(notes, /\[!WARNING\]/);
  assert.match(notes, /New features/);
  assert.match(notes, /Breaking changes/);
});

test('a manual rebuild without new commits takes the next patch', () => {
  assert.equal(plan().version, '0.1.14');
});

test('an unexpected stable baseline cannot trigger a 1.x release', () => {
  assert.throws(() => planRelease({ previousTag: 'v1.0.0', commits: [] }));
});

test('migration details preserve continuation lines and exclude unrelated trailers', () => {
  const { notes } = plan('fix: change imports\n\nBREAKING CHANGE: Back up first.\n  Then import.\nRefs: #12');
  assert.match(notes, /Back up first\. Then import\./);
  assert.doesNotMatch(notes, /Refs/);
});

test('a conventional PR title in a merge message can flag a breaking change', () => {
  const { notes, version } = plan('Merge pull request #17 from team/site\n\nfeat(web)!: move the site');
  assert.equal(version, '0.2.0');
  assert.match(notes, /Breaking changes[\s\S]*move the site/);
});

test('the desktop path filter includes shared code and packaging but skips independent projects', t => {
  const cwd = mkdtempSync(join(tmpdir(), 'mdt-inputs-test-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', args, { cwd, encoding: 'utf8' });
  git('init', '-q');
  const inputs = [
    'apps/desktop/src/App.tsx', 'apps/desktop/src-tauri/src/lib.rs', 'crates/mdt-api/src/lib.rs',
    'crates/mdt-core/Cargo.toml', 'crates/mdt-mobile/build.rs', 'apps/site/pages.yml',
    'apps/web/src/signature.ts', 'apps/web/src/verified-media.ts', 'algorithms/morning.edn',
    'scripts/clip_captions.py', 'scripts/build-desktop.sh', 'scripts/sign-macos.sh',
    'apps/landing/src/data/downloads.json', 'vendor/pkg/src/lib.rs', 'Cargo.lock', 'Cargo.toml',
    'pnpm-lock.yaml', 'index.html', 'package.json', 'vite.config.ts', 'tsconfig.json',
  ];
  for (const path of [...inputs, 'apps/landing/src/pages/index.astro', 'apps/landing/pnpm-lock.yaml',
    'apps/landing/public/favicon.svg', 'apps/web/src/main.tsx', 'docs/FILES.md', 'README.md',
    'crates/mdt-lab/src/lib.rs', 'crates/mdt-cli/src/main.rs', 'crates/mdt-core/tests/other.rs',
    '.github/workflows/website.yml']) {
    mkdirSync(join(cwd, path, '..'), { recursive: true });
    writeFileSync(join(cwd, path), 'test');
  }
  git('add', '.');
  const changed = git('diff', '--cached', '--name-only', '--', ...desktopPaths);
  assert.deepEqual(changed.trim().split('\n').sort(), inputs.sort());
});

test('the planner reads unshipped Git history and handles drafts, retries and other products', t => {
  const cwd = mkdtempSync(join(tmpdir(), 'mdt-release-test-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.org',
    '-c', 'commit.gpgsign=false', ...args], { cwd });
  git('init', '-q', '-b', 'main');
  git('commit', '-q', '--allow-empty', '-m', 'feat!: already shipped');
  git('tag', 'v0.1.10');
  const save = (file, text, message) => {
    writeFileSync(join(cwd, file), text);
    git('add', file);
    git('commit', '-qm', message);
  };
  mkdirSync(join(cwd, 'apps/landing'), { recursive: true });
  save('apps/landing/index.astro', 'new site', 'feat(landing)!: unrelated website redesign');
  git('tag', 'landing-only');
  git('switch', '-q', '-c', 'feature');
  save('index.html', 'audio', 'feat: add audio');
  git('switch', '-q', 'main');
  git('merge', '-q', '--no-ff', 'feature', '-m', 'Merge pull request #10 from team/feature\n\nfix: support playback');
  save('index.html', 'stop', 'fix: stop playback');
  save('README.md', 'docs', 'docs: unrelated text');

  const releases = [
    { tag_name: 'community-example' }, { tag_name: 'v0.1.10' }, { tag_name: 'v0.1.9' },
    { tag_name: 'v0.4.0', prerelease: true }, { tag_name: 'v0.2.0', draft: true },
  ];
  function run(runId, event = 'push', base = '') {
    const output = join(cwd, 'output-' + runId);
    writeFileSync(output, '');
    rmSync(join(cwd, 'release-notes.md'), { force: true });
    execFileSync(process.execPath, [fileURLToPath(new URL('./desktop-release.mjs', import.meta.url))], {
      cwd, input: JSON.stringify(releases),
      env: { ...process.env, GITHUB_EVENT_NAME: event, PR_BASE: base, GITHUB_RUN_ID: runId, GITHUB_OUTPUT: output },
    });
    return readFileSync(output, 'utf8').trim();
  }

  git('switch', '-q', '--detach', 'landing-only');
  assert.equal(run('41'), '');
  assert.equal(run('42', 'workflow_dispatch'), 'version=0.1.11');
  git('switch', '-q', 'main');
  assert.equal(run('43', 'pull_request', 'HEAD^'), '');
  assert.equal(run('44'), 'version=0.2.1');
  const notes = readFileSync(join(cwd, 'release-notes.md'), 'utf8');
  assert.match(notes, /add audio/);
  assert.match(notes, /stop playback/);
  assert.match(notes, /support playback/);
  assert.doesNotMatch(notes, /already shipped|unrelated|Breaking changes/);

  git('tag', 'v0.2.1');
  releases.push({ tag_name: 'v0.2.1', body: 'Built from main\r\n<!-- mdt-run:44 -->' });
  assert.equal(run('44'), 'version=0.2.1');
  assert.equal(run('45'), '');
  assert.equal(run('46', 'workflow_dispatch'), 'version=0.2.2');
  save('apps/landing/index.astro', 'second site', 'feat(landing)!: more copy');
  save('index.html', 'new app', 'fix: improve audio');
  assert.equal(run('47'), 'version=0.2.2');
  save('index.html', 'stop', 'revert: improve audio');
  assert.equal(run('48'), '');
  git('mv', 'index.html', 'apps/landing/moved.html');
  git('commit', '-qm', 'fix: remove the desktop entry point');
  assert.equal(run('49'), 'version=0.2.2');
});
