import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { desktopChanged, desktopPaths } from './desktop-inputs.mjs';

const tagPattern = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const conventional = /^([a-z][\w-]*)(?:\(([^)]+)\))?(!)?:\s+(.+)$/i;

// Keep commit text inside its list item, including Markdown links and images.
function plain(text) {
  return text.trim().replace(/\s+/g, ' ').replace(/[\\\x60*_[\]<>|]/g, '\\$&');
}

export function planRelease({ previousTag, commits }) {
  const match = tagPattern.exec(previousTag);
  if (!match || match[1] !== '0') throw new Error('Expected a v0.x.x desktop release');
  const minor = BigInt(match[2]);
  const patch = BigInt(match[3]);
  const sections = { 'Breaking changes': [], 'New features': [], Improvements: [], Fixes: [] };

  for (const { sha, message } of commits) {
    const [subject, ...body] = message.replaceAll('\r\n', '\n').split('\n');
    const merge = /^Merge (pull request|branch|remote-tracking branch) /.test(subject);
    // GitHub puts a merged pull request's title on the first nonblank body line.
    const heading = merge ? body.find(line => line.trim()) || '' : subject;
    const parsed = conventional.exec(heading);
    const migrations = [...message.matchAll(/^BREAKING[ -]CHANGE:[ \t]*(.*(?:\r?\n(?![\w-]+:|\s*$).+)*)/gm)];
    if (merge && !parsed && !migrations.length) continue;

    const type = parsed?.[1].toLowerCase();
    const breaking = parsed?.[3] || migrations.length;
    if (!breaking && type === 'chore' && /^sync (?:local )?main/i.test(parsed[4])) continue;
    const section = breaking ? 'Breaking changes' : type === 'feat' ? 'New features'
      : type === 'fix' ? 'Fixes' : 'Improvements';
    const scope = parsed?.[2] ? '**' + plain(parsed[2]) + '** · ' : '';
    const title = plain(parsed?.[4] || heading || subject);
    const instructions = migrations.map(m => plain(m[1])).filter(Boolean).join(' ');
    const detail = instructions ? '\n  - **Migration** — ' + instructions : '';
    sections[section].push('- ' + scope + title + ' (' + sha.slice(0, 10) + ')' + detail);
  }

  const breaking = sections['Breaking changes'].length > 0;
  const bumpMinor = breaking || sections['New features'].length > 0;
  const version = bumpMinor ? `0.${minor + 1n}.0` : `0.${minor}.${patch + 1n}`;
  const parts = [];
  if (breaking) {
    parts.push('> [!WARNING]\n> **Breaking changes.** Back up your profile and review compatibility before upgrading.');
  }
  for (const [name, entries] of Object.entries(sections)) {
    if (entries.length) parts.push('## ' + name + '\n\n' + entries.join('\n'));
  }
  return { version, notes: parts.join('\n\n') || (commits.length ? 'Maintenance updates.' : 'Rebuilt from the same source.') };
}

// Only published desktop releases define the range. Other products (e.g.
// community-<sha>), prereleases and failed draft uploads are not baselines.
export function selectTags(releases, runId) {
  const tags = releases.filter(r => !r.prerelease && tagPattern.test(r.tag_name))
    .sort((a, b) => b.tag_name.localeCompare(a.tag_name, 'en', { numeric: true }));
  const retry = tags.find(r => r.body?.split(/\r?\n/, 2)[1] === '<!-- mdt-run:' + runId + ' -->');
  const history = retry ? tags.slice(tags.indexOf(retry) + 1) : tags;
  const previous = history.find(r => !r.draft);
  return { previousTag: previous?.tag_name, retryTag: retry?.tag_name };
}

export function commitsSince(tag) {
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8' });
  if (tag) git('merge-base', '--is-ancestor', tag, 'HEAD');
  // Keep relevant PR titles as well as the changes on merged branches.
  const fields = git('log', '--show-pulls', '-z', '--format=%H%x00%B',
    tag ? tag + '..HEAD' : 'HEAD', '--', ...desktopPaths).split('\0');
  const commits = [];
  for (let i = 0; i < fields.length - 1; i += 2) {
    commits.push({ sha: fields[i], message: fields[i + 1] });
  }
  return commits;
}

if (import.meta.main) {
  const releases = JSON.parse(readFileSync(0, 'utf8'));
  const { previousTag, retryTag } = selectTags(releases, process.env.GITHUB_RUN_ID);
  // Compare the complete tree against what shipped, even if another push
  // replaced a queued run. Manual builds and retries keep their old semantics.
  const base = process.env.GITHUB_EVENT_NAME === 'pull_request' ? process.env.PR_BASE : previousTag;
  if (base && !retryTag && process.env.GITHUB_EVENT_NAME !== 'workflow_dispatch' && !desktopChanged(base)) {
    console.log('Desktop inputs unchanged since', base, '— skipping the desktop release.');
    process.exit(0);
  }
  const { version, notes } = planRelease({
    previousTag: previousTag ?? 'v0.0.0',
    commits: commitsSince(previousTag),
  });
  const reserved = new Set(releases.map(r => r.tag_name));
  const gitTags = execFileSync('git', ['tag', '-l', 'v*'], { encoding: 'utf8' });
  for (const tag of gitTags.split('\n')) reserved.add(tag);
  let next = retryTag ? retryTag.slice(1) : version;
  // A draft left behind by another run must not be overwritten or hide commits.
  while (!retryTag && reserved.has('v' + next)) {
    next = next.replace(/\d+$/, patch => String(BigInt(patch) + 1n));
  }
  if (!/^0\.\d+\.\d+$/.test(next)) throw new Error('Version must stay below 1.0');
  console.log('Desktop release', previousTag || '(first build)', '→', next);
  appendFileSync(process.env.GITHUB_OUTPUT, 'version=' + next + '\n');
  writeFileSync('release-notes.md', notes + '\n');
}
