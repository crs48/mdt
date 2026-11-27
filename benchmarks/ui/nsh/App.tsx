import { mount, signal, Scroll, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Input, TextView } from "nsh/base";
import { draft, posts } from "../fixture";

const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
function App() {
  const body = signal(draft);
  const page = signal(0);
  const running = signal(false);
  const summary = signal("Same 1,000 posts · 50 per page · local UI only");
  const run = async () => {
    running.set(true);
    const samples: number[] = [];
    for (let i = 0; i < 60; i++) {
      const start = performance.now();
      body.set(draft + `\n\nEdit ${i + 1}: native Markdown preview.`);
      await frame();
      samples.push(performance.now() - start);
    }
    samples.sort((a,b) => a-b);
    const result = {median_ms:samples[30],p95_ms:samples[56],samples:60};
    console.log("MDT_BENCH_EDIT " + JSON.stringify(result));
    summary.set(`Edit proxy: median ${result.median_ms.toFixed(1)} ms · p95 ${result.p95_ms.toFixed(1)} ms`);
    running.set(false);
  };
  requestAnimationFrame(() => requestAnimationFrame(() => console.log("MDT_BENCH_READY")));
  return (
    <Scroll class="flex-1 bg-background text-foreground" contentClass="p-6 gap-5">
      <Text class="text-3xl font-semibold">MDT · Native Shell</Text>
      <Text class="text-sm text-muted-foreground">{summary()}</Text>
      <View class="rounded-lg border border-border bg-card p-5 gap-4">
        <Text class="text-lg font-semibold">Write a post</Text>
        <Input accessibilityLabel="Post Markdown" multiline value={body()} onChange={({value}) => body.set(value)} class="h-40 rounded-md border border-input p-3" />
        <TextView markdown={body()} selectable />
        <Button disabled={running()} onPress={run} class="rounded-md bg-primary px-4 py-3"><Text class="text-primary-foreground">Run update benchmark</Text></Button>
      </View>
      <View class="flex-row items-center gap-4">
        <Button disabled={page()===0} onPress={() => page.set(page()-1)} class="rounded-md border border-input p-3"><Text>Previous</Text></Button>
        <Text>Page {page()+1} / 20</Text>
        <Button disabled={page()===19} onPress={() => page.set(page()+1)} class="rounded-md border border-input p-3"><Text>Next</Text></Button>
      </View>
      <Each of={posts.slice(page()*50,(page()+1)*50)} key={(post) => post.id}>
        {(post) => <View class="border-b border-border py-4 gap-2"><Text class="text-sm font-semibold">{post().author}</Text><TextView markdown={post().body} selectable /></View>}
      </Each>
    </Scroll>
  );
}
mount(() => <Window id="main" title="MDT NSH Bench" defaultSize={{width:1000,height:800}}><App /></Window>);
