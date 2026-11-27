import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@ui-sdk/react/button";
import { Textarea } from "@ui-sdk/react/textarea";
import { Markdown } from "../../../apps/desktop/src/Markdown";
import { draft, posts } from "../fixture";
import "katex/dist/katex.min.css";
import "./style.css";
const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
function App() {
  const [body,setBody] = useState(draft);
  const [page,setPage] = useState(0);
  const [running,setRunning] = useState(false);
  const [summary,setSummary] = useState("Same 1,000 posts · 50 per page · local UI only");
  useEffect(() => { void frame().then(() => invoke("bench_log",{message:"MDT_BENCH_READY"})); },[]);
  const run = async () => {
    setRunning(true);
    const samples: number[] = [];
    for(let i=0;i<60;i++) {
      const start=performance.now();
      setBody(draft+`\n\nEdit ${i+1}: native Markdown preview.`);
      await frame();
      samples.push(performance.now()-start);
    }
    samples.sort((a,b)=>a-b);
    const result={median_ms:samples[30],p95_ms:samples[56],samples:60};
    await invoke("bench_log",{message:"MDT_BENCH_EDIT "+JSON.stringify(result)});
    setSummary(`Edit proxy: median ${result.median_ms.toFixed(1)} ms · p95 ${result.p95_ms.toFixed(1)} ms`);
    setRunning(false);
  };
  return <main><h1>MDT · Tauri + React</h1><p>{summary}</p><section><h2>Write a post</h2>
    <Textarea aria-label="Post Markdown" value={body} onValueChange={setBody}/><Markdown body={body}/>
    <Button disabled={running} onClick={run}>Run update benchmark</Button></section>
    <nav><Button disabled={page===0} onClick={()=>setPage(page-1)}>Previous</Button><span>Page {page+1} / 20</span><Button disabled={page===19} onClick={()=>setPage(page+1)}>Next</Button></nav>
    {posts.slice(page*50,(page+1)*50).map(post=><article key={post.id}><strong>{post.author}</strong><Markdown body={post.body}/></article>)}
  </main>;
}
createRoot(document.getElementById("root")!).render(<App/>);
