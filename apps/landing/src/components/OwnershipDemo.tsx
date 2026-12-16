import * as Tabs from '@radix-ui/react-tabs';
import { useRef, useState } from 'react';
import posts from '../data/thread.json';
import { asset } from '../lib/utils';
import '../styles/ownership.css';

type Post = typeof posts[number];

function Avatar({ name }: { name: string }) {
  const mira = name === 'Mira Chen';
  const petals = mira ? '#94ebd2' : '#ffe1a8';
  return (
    <svg className="own-avatar" viewBox="0 0 36 36" width="36" height="36" aria-hidden="true">
      <circle cx="18" cy="18" r="17.5" fill={mira ? '#1d4b4b' : '#564925'} stroke={petals} strokeOpacity=".35" />
      <g fill={petals}>
        {[0, 72, 144, 216, 288].map(angle => (
          <g key={angle} transform={`rotate(${angle - 13} 18 18)`}>
            {mira ? <ellipse cx="18" cy="10" rx="3.25" ry="5.9" /> : <path d="M18 4 23 10 18 15 13 10Z" />}
          </g>
        ))}
      </g>
    </svg>
  );
}

function DownloadIcon() {
  return <svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
    <path d="M8 1.5V10m-3.5-3.5L8 10l3.5-3.5M2 10v3a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1v-3" />
  </svg>;
}

function SignedFile({ post }: { post: Post }) {
  const [expanded, setExpanded] = useState(false);
  const [copy, setCopy] = useState<'idle' | 'copied' | 'error'>('idle');
  const preview = post.raw.replace(/^signature = "(.{12}).+"$/m, 'signature = "$1…"');

  async function copyOriginal() {
    try {
      await navigator.clipboard.writeText(post.raw);
      setCopy('copied');
    } catch {
      setCopy('error');
    }
  }

  return (
    <div className="own-signed">
      <div className="own-tools">
        <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
          {expanded ? 'Fold signature' : 'Show full signature'}
        </button>
        <button type="button" onClick={copyOriginal} aria-live="polite">
          {copy === 'copied' ? 'Copied ✓' : 'Copy full file'}
        </button>
      </div>
      <pre key={String(expanded)} tabIndex={0} aria-label={`${post.name}’s signed file`}><code>{expanded ? post.raw : preview}</code></pre>
      <div className="own-tools">
        <span role="status">{copy === 'error' ? 'Can’t copy. Download instead.' : expanded ? 'Complete original' : 'Only the signature is folded.'}</span>
        <a href={asset(`examples/thread/${post.filename}`)} download><DownloadIcon /> Save .mdt</a>
      </div>
    </div>
  );
}

export default function OwnershipDemo() {
  const [post, select] = useState(posts[1]);
  const note = useRef<HTMLDivElement>(null);
  const previous = posts.find(p => p.id === post.replyTo);
  const next = posts.find(p => p.replyTo === post.id);
  const file = `${String(posts.indexOf(post) + 1).padStart(2, '0')}-${post.name.split(' ')[0]}.md`;

  function follow(linkedPost: Post) {
    // The link just followed can disappear on the first or last note.
    note.current?.focus({ preventScroll: true });
    select(linkedPost);
  }

  return (
    <div className="own-demo">
      <div className="own-columns">
        <div className="own-thread" role="group" aria-label="Select a post to see its file">
          <div className="own-label">
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round">
              <path d="M16.5 3a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H8l-5.5 3V4.5A1.5 1.5 0 0 1 4 3Z" />
            </svg>
            Manzanita <span>3 posts</span>
          </div>
          <div className="own-posts">
            {posts.map(p => (
              <button type="button" className="own-post" key={p.id} aria-pressed={post === p} onClick={() => select(p)}>
                <Avatar name={p.name} />
                <span><strong>{p.name}</strong>{p.body}</span>
                <svg className="own-arrow" aria-hidden="true" width="17" height="17" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M2 8h12m-5-5 5 5-5 5" />
                </svg>
              </button>
            ))}
          </div>
        </div>
        <Tabs.Root className="own-viewer" defaultValue="note">
          <Tabs.List className="own-tabs" aria-label="View selected post as">
            <Tabs.Trigger value="note">Reading copy</Tabs.Trigger>
            <Tabs.Trigger value="original">Signed original</Tabs.Trigger>
          </Tabs.List>
          <span className="sr-only" role="status">Post {posts.indexOf(post) + 1} of 3 by {post.name}. {post.body}</span>
          <Tabs.Content value="note" className="own-note" ref={note}>
            <div className="own-path">
              <svg aria-hidden="true" width="17" height="17" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.35" strokeLinejoin="round">
                <path d="M1.5 14V4a1 1 0 0 1 1-1H7l2 2h6.5a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1Z" />
              </svg>
              Manzanita / <strong>{file}</strong>
            </div>
            <div className="own-author"><span aria-hidden="true"># </span>{post.name}</div>
            <div className="own-body">{post.body}</div>
            <div className="own-links">
              {previous && <button type="button" onClick={() => follow(previous)}>Reply to <span>{previous.name}</span></button>}
              {next && <button type="button" onClick={() => follow(next)}>Read <span>{next.name}’s reply</span></button>}
            </div>
          </Tabs.Content>
          <Tabs.Content value="original">
            <SignedFile key={post.id} post={post} />
          </Tabs.Content>
        </Tabs.Root>
      </div>
      <div className="own-bottom">
        <span>Three signed posts from a fictional thread, plus linked Markdown notes made for this example.</span>
        <a href={asset('examples/manzanita.zip')} download><DownloadIcon /> Download the folder <small>.zip</small></a>
      </div>
    </div>
  );
}
