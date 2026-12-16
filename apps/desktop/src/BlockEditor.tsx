import {
  BlockNoteSchema,
  BlockNoteEditor,
  createInlineContentSpec,
  defaultBlockSpecs,
  defaultInlineContentSpecs,
  defaultStyleSpecs,
} from "@blocknote/core";
import { withCollaboration } from "@blocknote/core/yjs";
import { BlockNoteView } from "@blocknote/mantine";
import "@blocknote/mantine/style.css";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Bold,
  Italic,
  Code,
  Heading2,
  Quote,
  List,
  Link2,
  Undo,
  Redo,
} from "lucide-react";
import type { Props } from "./ComposerEditor";
import { webUrl } from "./display";
import type { XmlFragment } from "yjs";

const b = defaultBlockSpecs;
const { bold, italic, code, strike } = defaultStyleSpecs;
// Keep only blocks and styles with a portable Markdown representation.
// An asset is always a local hash. Never load an image URL from pasted HTML.
function makeSchema(current: () => Pick<Props, "files" | "media">) {
  const asset = createInlineContentSpec(
    {
      type: "asset",
      content: "none",
      propSchema: { hash: { default: "" }, name: { default: "" } },
    },
    {
      render({ props }) {
        const dom = document.createElement("span");
        dom.className = "draft-file";
        const { files, media } = current();
        const file = files.find((f) => f.hash === props.hash);
        if (
          file?.mime.startsWith("image/") &&
          media[file.hash] &&
          media[file.hash] !== "download-only"
        ) {
          const img = document.createElement("img");
          img.src = media[file.hash];
          img.alt = file.name;
          dom.append(img);
        }
        dom.append(file?.name ?? props.name);
        return { dom };
      },
      toExternalHTML({ props }) {
        const dom = document.createElement("span");
        dom.textContent =
          "![" +
          props.name.replace(/[\\[\]]/g, "\\$&") +
          "](media/" +
          props.hash +
          ")";
        return { dom };
      },
    },
  );
  return BlockNoteSchema.create({
    blockSpecs: {
      paragraph: b.paragraph,
      heading: b.heading,
      bulletListItem: b.bulletListItem,
      numberedListItem: b.numberedListItem,
      checkListItem: b.checkListItem,
      quote: b.quote,
      codeBlock: b.codeBlock,
      divider: b.divider,
    },
    styleSpecs: { bold, italic, code, strike },
    inlineContentSpecs: { ...defaultInlineContentSpecs, asset },
  });
}
export type Session = {
  fragment: XmlFragment;
  user: { name: string; color: string };
};
export function makeEditor(
  current: () => Pick<Props, "files" | "media"> = () => ({
    files: [],
    media: {},
  }),
  session?: Session,
  placeholder = "Write together…",
) {
  const options = {
    schema: makeSchema(current),
    placeholders: { default: placeholder },
    domAttributes: {
      editor: {
        role: "textbox",
        "aria-label": placeholder,
        "aria-multiline": "true",
      },
    },
  };
  return BlockNoteEditor.create(
    session ? withCollaboration({ ...options, collaboration: session }) : options,
  );
}
export type Editor = ReturnType<typeof makeEditor>;
// BlockNote escapes Markdown punctuation in custom inline content. Use
// collision-resistant placeholders only for actual asset nodes, as on import.
export function exportText(editor: Editor, blocks = editor.document) {
  const refs: string[] = [];
  const token = "MDT" + crypto.randomUUID().replaceAll("-", "");
  function encode(list: typeof blocks): typeof blocks {
    return list.map((block) => {
      const copy = { ...block, children: encode(block.children) };
      if (copy.content)
        copy.content = copy.content.map((item) => {
          if (item.type !== "asset") return item;
          const { name, hash } = item.props;
          if (!/^[0-9a-f]{64}$/.test(hash))
            throw Error("Invalid media reference");
          const label = name
            .replace(/[\r\n]/g, " ")
            .replace(/[\\[\]]/g, "\\$&");
          const key = refs.push("![" + label + "](media/" + hash + ")");
          return { type: "text" as const, styles: {}, text: token + key + "Z" };
        });
      return copy;
    });
  }
  const text = editor.blocksToMarkdownLossy(encode(blocks)).trimEnd();
  return refs.length
    ? text.replace(
        new RegExp(token + "(\\d+)Z", "g"),
        (_, key) => refs[Number(key) - 1],
      )
    : text;
}

export function importText(editor: Editor, text: string) {
  // Markdown import strips trailing whitespace, including the delimiter after a prefilled tag.
  if (/^#[a-z0-9.-]+\/o\/[a-z0-9-]+ $/.test(text))
    return [{ type: "paragraph" as const, content: text }];
  if (text === "# ")
    return [{ type: "heading" as const, props: { level: 1 as const } }];
  const refs: { hash: string; name: string }[] = [];
  const token = "MDT" + crypto.randomUUID().replaceAll("-", "");
  const replaced = text.replace(
    /!\[((?:\\.|[^\]\\\n])*)\]\(media\/([a-f0-9]{64})\)/g,
    (_, name, hash) =>
      token + refs.push({ name: name.replace(/\\(.)/g, "$1"), hash }) + "Z",
  );
  const blocks = editor.tryParseMarkdownToBlocks(replaced);
  function restore(list: typeof blocks) {
    for (const block of list) {
      if (block.content)
        block.content = block.content.flatMap<(typeof block.content)[number]>(
          (item) => {
            if (!("text" in item)) return [item];
            return item.text
              .split(new RegExp(token + "(\\d+)Z", "g"))
              .flatMap<NonNullable<typeof block.content>[number]>((str, i) =>
                i % 2
                  ? [
                      {
                        type: "asset",
                        content: undefined,
                        props: refs[Number(str) - 1],
                      },
                    ]
                  : str
                    ? [{ ...item, text: str }]
                    : [],
              );
          },
        );
      restore(block.children);
    }
  }
  if (refs.length) restore(blocks);
  return blocks.length ? blocks : [{ type: "paragraph" as const }];
}
export default function BlockEditor(props: Props & { session?: Session }) {
  const latest = useRef(props);
  latest.current = props;
  const previous = useRef<string | undefined>(undefined);
  const [link, setLink] = useState<string | null>(null);
  const editor = useMemo(
    () => makeEditor(() => latest.current, props.session, props.placeholder),
    [props.session],
  );
  useLayoutEffect(() => {
    if (!props.session && previous.current !== props.text) {
      previous.current = props.text;
      if (props.text || editor.document.length)
        editor.replaceBlocks(editor.document, importText(editor, props.text));
      editor.setTextCursorPosition(editor.document.at(-1)!, "end");
    }
  }, [editor, props.text, props.session]);
  useLayoutEffect(() => {
    editor.focus();
    refreshControls();
  }, [editor]);
  const [pressed, setPressed] = useState<string[]>([]);
  function refreshControls() {
    // A pending mark applies to the next keystroke, even on an empty line.
    const { storedMarks, selection } = editor.prosemirrorState;
    const marks = (storedMarks ?? selection.$to.marks()).map(
      (m) => m.type.name,
    );
    const block = editor.getTextCursorPosition().block.type;
    const active = [
      marks.includes("bold") && "Bold",
      marks.includes("italic") && "Italic",
      marks.includes("code") && "Code",
      block === "heading" && "Heading",
      block === "quote" && "Quote",
      block === "bulletListItem" && "List",
    ].filter((v): v is string => !!v);
    setPressed((prev) => (prev.join() === active.join() ? prev : active));
  }
  function insert() {
    if (link && webUrl(link)) {
      editor.focus();
      editor.createLink(link, editor.getSelectedText() || link);
      setLink(null);
    }
  }
  const block = (type: "heading" | "quote" | "bulletListItem") => {
    const active = editor.getTextCursorPosition().block;
    editor.updateBlock(
      active,
      active.type === type
        ? { type: "paragraph" }
        : type === "heading"
          ? { type, props: { level: 2 } }
          : { type },
    );
  };
  const keys: Record<string, string> = {
    Bold: "B",
    Italic: "I",
    Code: "E",
    Heading: "Alt + 2",
    Quote: "Alt + Q",
    List: "Shift + 8",
    Undo: "Z",
    Redo: "Y",
  };
  const tools: [string, typeof Bold, () => void][] = [
    ["Bold", Bold, () => editor.toggleStyles({ bold: true })],
    ["Italic", Italic, () => editor.toggleStyles({ italic: true })],
    ["Code", Code, () => editor.toggleStyles({ code: true })],
    ["Heading", Heading2, () => block("heading")],
    ["Quote", Quote, () => block("quote")],
    ["List", List, () => block("bulletListItem")],
    ["Link", Link2, () => setLink(link === null ? "" : null)],
    ["Undo", Undo, () => editor.undo()],
    ["Redo", Redo, () => editor.redo()],
  ];
  return (
    <div
      className="block-editor"
      onKeyUp={(e) => {
        if (e.ctrlKey || e.metaKey) refreshControls();
      }}
    >
      <div className="rich-tools">
        {tools.map(([name, Icon, action]) => (
          <button
            type="button"
            key={name}
            aria-label={name}
            aria-pressed={
              ["Link", "Undo", "Redo"].includes(name)
                ? undefined
                : pressed.includes(name)
            }
            data-tip={keys[name] ? name + "|Mod + " + keys[name] : name}
            disabled={props.disabled}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              editor.focus();
              action();
              refreshControls();
            }}
          >
            <Icon size={15} />
          </button>
        ))}
      </div>
      {link !== null && (
        <div className="rich-tools">
          <input
            aria-label="Link URL"
            autoFocus
            value={link}
            placeholder="https://"
            onChange={(e) => setLink(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                insert();
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setLink(null);
                editor.focus();
              }
            }}
          />
          <button
            type="button"
            data-tip="Insert link|Enter"
            disabled={!webUrl(link)}
            onClick={insert}
          >
            Insert link
          </button>
        </div>
      )}
      <div className="rich-writing">
        <BlockNoteView
          editor={editor}
          theme="dark"
          editable={!props.disabled}
          filePanel={false}
          formattingToolbar={false}
          emojiPicker={false}
          onSelectionChange={refreshControls}
          onChange={() => {
            refreshControls();
            const text = exportText(editor);
            if (previous.current !== text) {
              previous.current = text;
              latest.current.onChange(text);
            }
          }}
        />
      </div>
      {props.files.length > 0 && (
        <div className="rich-tools">
          Insert here{" "}
          {props.files.map((f) => (
            <button
              type="button"
              disabled={props.disabled}
              key={f.hash}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                editor.focus();
                editor.insertInlineContent([
                  { type: "asset", props: { hash: f.hash, name: f.name } },
                ]);
              }}
            >
              {f.name}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
