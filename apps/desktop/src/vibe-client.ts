import { Channel, invoke } from "@tauri-apps/api/core";
import { createOpenAICompatible } from "@ai-sdk/openai-compatible";
import {
  ToolLoopAgent,
  isStepCount,
  tool,
  jsonSchema,
  type JSONSchema7,
  type ToolSet,
} from "ai";
import { elementsSchema, type Elements } from "./ChatElements";
import { z } from "zod";
const stages: Record<string, string> = {
  library: "Gathering library context…",
  reading: "Reading library…",
  searching: "Searching tracker…",
  proposing: "Preparing a proposal…",
  starting: "Starting model…",
  waiting: "Waiting for response…",
  session: "Session started…",
  thinking: "Thinking…",
  writing: "Writing response…",
  finishing: "Finishing up…",
};
export function progressChannel(activity: (step: string) => void) {
  const progress = new Channel<string>();
  progress.onmessage = (code) => {
    if (Object.hasOwn(stages, code)) activity(stages[code]);
  };
  return progress;
}
export type Config = {
  provider: "local" | "claude" | "codex";
  endpoint: string;
  allow_lan: boolean;
  model: string;
  reasoning_effort?: string;
  cli_path: string;
  include_private: boolean;
  tools: boolean;
};
export type Attribution = {
  chat_history?: string;
  provider: string;
  model?: string | null;
  reported: boolean;
};
export type Message = {
  local?: boolean;
  preview?: string;
  attribution?: Attribution;
  role: "user" | "assistant";
  content: string;
};
export type Conversation = {
  archived?: boolean;
  updated_at?: number;
  location?: string;
  id: string;
  name: string;
  messages: Message[];
  code: string;
};
export type Workspace = {
  messages: Message[];
  code: string;
  chats?: Conversation[];
};
export type Snapshot = {
  config: Config;
  workspace: Workspace;
  claude_path: string | null;
  codex_models?: { slug: string; efforts: string[] }[];
  codex_path: string | null;
  instructions: string;
};
type Transport =
  | { type: "start"; status: number; content_type: string }
  | { type: "chunk"; data: number[] }
  | { type: "end" };

const nativeFetch: typeof fetch = async (input, init) => {
  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.href
        : input.url;
  if (!url.endsWith("/chat/completions") || typeof init?.body !== "string")
    throw new Error("Unsupported model request");
  const id = crypto.randomUUID();
  const channel = new Channel<Transport>();
  return new Promise<Response>((resolve, reject) => {
    let stream: ReadableStreamDefaultController<Uint8Array> | undefined;
    let finished = false;
    const cleanup = () => init.signal?.removeEventListener("abort", abort);
    const fail = (error: unknown) => {
      if (finished) return;
      finished = true;
      cleanup();
      reject(error);
      stream?.error(error);
    };
    const abort = () => {
      void invoke("vibe_cancel", { id });
      fail(new DOMException("Generation stopped", "AbortError"));
    };
    if (init.signal?.aborted) {
      abort();
      return;
    }
    init.signal?.addEventListener("abort", abort, { once: true });
    channel.onmessage = (event) => {
      if (finished) return;
      if (event.type === "start")
        resolve(
          new Response(
            new ReadableStream<Uint8Array>({
              start(controller) {
                stream = controller;
              },
              cancel() {
                abort();
              },
            }),
            {
              status: event.status,
              headers: { "Content-Type": event.content_type },
            },
          ),
        );
      else if (event.type === "chunk")
        stream?.enqueue(new Uint8Array(event.data));
      else {
        finished = true;
        cleanup();
        stream?.close();
      }
    };
    void invoke("vibe_request", { id, body: init.body, channel }).catch(fail);
  });
};

export type LibraryAccess = { proposals: boolean; network: boolean };
type Descriptor = {
  name: string;
  description: string;
  inputSchema: JSONSchema7;
};

export async function chat(
  snapshot: Snapshot,
  messages: Message[],
  signal: AbortSignal,
  onText: (text: string) => void,
  onActivity: (text: string) => void,
  onView: (html: string) => void,
  access?: LibraryAccess,
  onAttribution?: (credit: Attribution) => void,
  onElements?: (elements: Elements) => void,
) {
  const { config } = snapshot;
  const scope = {
    network: !!access?.network,
    proposals: !!access?.proposals,
  };
  if (
    messages.length > 30 ||
    messages.some((m) => m.local || m.preview !== undefined)
  )
    throw Error("Only regular conversation messages can go to a model.");
  messages = messages.map(({ role, content }) => ({ role, content }));
  const requested = {
    provider: config.provider,
    model: config.model,
    reported: false,
  };
  onActivity("Waiting for response…");
  if (config.provider !== "local") {
    const id = crypto.randomUUID();
    const cancel = () => {
      void invoke("vibe_cancel", { id });
    };
    signal.addEventListener("abort", cancel, { once: true });
    try {
      const reply = await invoke<
        string | { text: string; attribution: Attribution }
      >("vibe_cli_chat", {
        progress: progressChannel(onActivity),
        id,
        messages,
        library: !!access,
        ...scope,
      });
      if (signal.aborted)
        throw new DOMException("Generation stopped", "AbortError");
      const answer = typeof reply === "string" ? reply : reply.text;
      onAttribution?.(
        typeof reply === "string" ? requested : reply.attribution,
      );
      onText(answer);
      return answer;
    } finally {
      signal.removeEventListener("abort", cancel);
    }
  }
  const execute = (name: string, args: unknown) => {
    signal.throwIfAborted();
    const tools: Record<string, string> = {
      search_posts: "Searching posts…",
      read_post: "Reading post…",
      library_stats: "Checking library…",
    };
    onActivity(
      name.startsWith("propose_")
        ? stages.proposing
        : (tools[name] ?? "Running tool…"),
    );
    return invoke("vibe_tool", { name, args, ...scope }).finally(() =>
      onActivity("Waiting for response…"),
    );
  };
  const provider = createOpenAICompatible({
    name: "mdt-local",
    baseURL: "http://mdt-model/v1",
    fetch: nativeFetch,
  });
  const nativeTools: ToolSet = {};
  if (config.tools && access) {
    // Match the native MCP catalog for this turn. Native code validates each
    // call against the same scope before dispatching it.
    const descriptors = await invoke<Descriptor[]>("vibe_tools", scope);
    signal.throwIfAborted();
    for (const { name, description, inputSchema } of descriptors) {
      nativeTools[name] = tool({
        description,
        inputSchema: jsonSchema(inputSchema),
        execute: (args) => execute(name, args),
      });
    }
  }
  const tools = {
    ...nativeTools,
    set_view: tool({
      description:
        "Draft or replace a complete standalone HTML view. The user chooses when to run it.",
      inputSchema: z.object({ html: z.string().max(128 * 1024) }).strict(),
      execute: async ({ html }) => {
        onActivity("Preparing preview…");
        onView(html);
        return { saved: true, running: false };
      },
    }),
  };
  const presentation = onElements
    ? {
        present_options: tool({
          description:
            "Show up to three follow-up messages or alternative drafts alongside your answer. Continue with a short text reply.",
          inputSchema: elementsSchema,
          execute: async (elements) => {
            onActivity("Preparing suggestions…");
            onElements(elements);
            return { shown: true };
          },
        }),
      }
    : undefined;
  const agent = new ToolLoopAgent({
    model: provider(config.model),
    instructions: snapshot.instructions,
    tools: config.tools
      ? access
        ? { ...tools, ...presentation }
        : presentation
      : undefined,
    stopWhen: isStepCount(6),
    maxOutputTokens: 4096,
    maxRetries: 0,
  });
  const result = await agent.stream({ messages, abortSignal: signal });
  let answer = "";
  for await (const part of result.fullStream) {
    if (part.type === "reasoning-start") onActivity("Thinking…");
    if (part.type === "text-start") onActivity("Writing response…");
    if (part.type === "text-delta") {
      answer += part.text;
      onText(answer);
    }
    if (part.type === "error") throw part.error;
  }
  if (signal.aborted)
    throw new DOMException("Generation stopped", "AbortError");
  const model = (await result.response).modelId;
  onAttribution?.(
    model && model !== config.model
      ? { provider: "local", model, reported: true }
      : requested,
  );
  return answer;
}
export function extractView(text: string): string | undefined {
  const html = [...text.matchAll(/```html\s*\n([\s\S]*?)```/gi)]
    .at(-1)?.[1]
    .trim();
  if (html) return html;
  // Some small local models print a tool request instead of issuing a function call.
  // Recover only its HTML draft. This never executes it or any other printed tool.
  for (const block of text.matchAll(/```(?:json)?\s*\n([\s\S]*?)```/gi)) {
    try {
      const value: unknown = JSON.parse(block[1]);
      if (
        typeof value === "object" &&
        value !== null &&
        "name" in value &&
        value.name === "set_view" &&
        "parameters" in value
      ) {
        const params = value.parameters;
        if (
          typeof params === "object" &&
          params !== null &&
          "html" in params &&
          typeof params.html === "string" &&
          params.html.length <= 128 * 1024
        )
          return params.html;
      }
    } catch {
      /* Text fences are not tool calls. */
    }
  }
  return undefined;
}
