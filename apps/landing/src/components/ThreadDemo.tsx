import { useState } from 'react';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './ui/tabs';
import { asset, cn } from '../lib/utils';
import posts from '../data/thread.json';

const short = (value: string) => `${value.slice(0, 8)}…`;
const displayFile = (raw: string) => raw.replace(/^(id|signature|author|reply_to) = "([A-Za-z0-9_-]+)"$/gm, (_, key, value: string) => `${key} = "${value.slice(0, 12)}…"`);

export default function ThreadDemo() {
  const [selected, setSelected] = useState(0);
  const [copyResult, setCopyResult] = useState<{ id: string; ok: boolean } | null>(null);
  const post = posts[selected];
  const copied = copyResult?.id === post.id && copyResult.ok;
  const copyError = copyResult?.id === post.id && !copyResult.ok;
  const choose = (index: number) => { setSelected(index); setCopyResult(null); };
  async function copy() {
    try {
      await navigator.clipboard.writeText(post.raw);
      setCopyResult({ id: post.id, ok: true });
    } catch { setCopyResult({ id: post.id, ok: false }); }
  }
  return (
    <div className="demo-frame">
      <div className="demo-toolbar">
        <span className="inline-flex items-center gap-2"><span className="size-1.5 rounded-full bg-foreground" /> A conversation you can keep</span>
        <span className="font-mono text-[11px] text-muted-foreground">3 posts → 3 files</span>
      </div>
      <div className="demo-columns">
        <section className="thread-panel" id="sample-thread" aria-label="Example conversation">
          <div className="panel-label">IN YOUR FEED</div>
          <div className="thread-posts">
            {posts.map((item, index) => (
              <button key={item.id} className={cn('thread-post', selected === index && 'selected')} onClick={() => {
                choose(index);
                if (window.matchMedia('(max-width:760px)').matches) {
                  document.querySelector<HTMLElement>('.files-panel')?.focus();
                }
              }} aria-pressed={selected === index} aria-label={`View ${item.name}’s ${index === 0 ? 'post' : 'reply'} as a file`}>
                <span className="thread-avatar" aria-hidden="true">{item.initial}</span>
                <span className="block min-w-0">
                  <span className="flex items-center gap-2"><strong className="text-[13px] font-semibold">{item.name}</strong><span className="text-[11px] text-muted-foreground">{index ? 'reply' : 'just now'}</span></span>
                  <span className="mt-2 block text-[14px] leading-relaxed">{item.body}</span>
                  <span className="mt-4 flex items-center gap-1.5 font-mono text-[10px] text-muted-foreground"><FileIcon />{short(item.id)}.mdt<span className="ml-auto text-[14px]" aria-hidden="true">↗</span></span>
                </span>
              </button>
            ))}
          </div>
          <p className="panel-footnote">Select a post. See the file behind it.</p>
        </section>
        <section className="files-panel" tabIndex={-1} aria-label="Files behind the conversation">
          <div className="panel-label flex items-center justify-between"><span>IN YOUR FOLDER</span><span className="font-mono normal-case tracking-normal">library/</span></div>
          <div className="file-tree" role="group" aria-label="Choose a local post file">
            {posts.map((item, index) => (
              <button key={item.id} onClick={() => choose(index)} aria-pressed={selected === index} className={cn('file-row', selected === index && 'selected')}>
                <FileIcon /><span className="truncate"><span className="text-muted-foreground">accounts/{short(item.author)}/posts/{short(item.id)}/</span>{short(item.id)}.mdt</span>
              </button>
            ))}
          </div>
          <Tabs defaultValue="file" className="file-viewer">
            <div className="file-viewer-bar">
              <TabsList aria-label="View selected file"><TabsTrigger value="file">Portable .mdt</TabsTrigger><TabsTrigger value="read">Reading view</TabsTrigger></TabsList>
              <button className="text-button" onClick={copy} aria-label="Copy complete signed Markdown file">{copied ? 'Copied ✓' : 'Copy'}</button>
            </div>
            <TabsContent value="file"><pre className="source-code" tabIndex={0} aria-label={`${post.name}’s signed MDT file`}><code>{displayFile(post.raw)}</code></pre></TabsContent>
            <TabsContent value="read"><div className="reading-view"><span className="text-xs text-muted-foreground">{post.name} · signed Markdown</span><p className="mt-5 text-xl leading-relaxed tracking-tight">{post.body}</p>{post.replyTo && <p className="mt-7 font-mono text-[11px] text-muted-foreground">reply_to = {short(post.replyTo)}</p>}</div></TabsContent>
          </Tabs>
          <div className="file-footer"><span>IDs and proofs shortened for display.</span><a href={asset(`examples/thread/${post.filename}`)} download>Download full .mdt <span aria-hidden="true">↓</span></a></div>
          <a className="mt-4 inline-block text-xs underline min-[761px]:hidden" href="#sample-thread" onClick={event=>{
            event.preventDefault();
            const selectedPost=document.querySelector<HTMLElement>('#sample-thread [aria-pressed="true"]');
            selectedPost?.focus({preventScroll:true});
            selectedPost?.scrollIntoView({block:'center'});
          }}>↑ Back to thread</a>
          <span className="sr-only" role="status">{copyError ? 'Copy is unavailable. Use Download full .mdt instead.' : copied ? 'Complete signed Markdown copied.' : ''}</span>
        </section>
      </div>
    </div>
  );
}

function FileIcon() {
  return <svg width="13" height="15" viewBox="0 0 16 18" fill="none" aria-hidden="true" className="shrink-0"><path d="M9.5 1H3a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V5.5L9.5 1Z" stroke="currentColor" strokeWidth="1.2" /><path d="M9 1v5h5M5 10h6M5 13h4" stroke="currentColor" strokeWidth="1.2" /></svg>;
}
