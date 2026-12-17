import {
  Hash,
  House,
  Compass,
  Search,
  SquarePen,
  Keyboard,
  LibraryBig,
  UsersRound,
  ArrowDownUp,
  Rows3,
  PanelRight,
  Bookmark,
  UserRound,
  Sparkles,
  FileInput,
} from "lucide-react";
import { useRef, useState } from "react";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "@ui-sdk/react/command";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogShortcut,
  DialogTitle,
  DialogTrigger,
} from "@ui-sdk/react/dialog";

export type QuickAction = {
  id: string;
  label: string;
  keywords?: string[];
  detail: string;
  run: () => void;
};

function ActionIcon({ id }: { id: string }) {
  const Icon =
    (
      {
        tags: Hash,
        people: UsersRound,
        feed: House,
        discover: Compass,
        search: Search,
        compose: SquarePen,
        keys: Keyboard,
        library: LibraryBig,
        network: UsersRound,
        transfers: ArrowDownUp,
        density: Rows3,
        reader: PanelRight,
        bookmarks: Bookmark,
        profile: UserRound,
        vibe: Sparkles,
      } as Record<string, typeof House>
    )[id] ?? FileInput;
  return <Icon size={15} strokeWidth={1.6} />;
}
export function QuickActions({ actions }: { actions: QuickAction[] }) {
  const [open, setOpen] = useState(false);
  const [session, setSession] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const returnFocus = useRef<HTMLElement | null>(null);
  const chosenAction = useRef<(() => void) | undefined>(undefined);
  const restoreFocus = useRef(true);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (next) {
          if (document.querySelector("dialog[open]")) return;
          restoreFocus.current = true;
          setSession((value) => value + 1);
          returnFocus.current =
            document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
        }
        setOpen(next);
      }}
      onOpenChangeComplete={(visible) => {
        if (visible) return;
        const run = chosenAction.current;
        chosenAction.current = undefined;
        if (run) requestAnimationFrame(run);
      }}
    >
      <DialogTrigger
        className="ui-button quick-actions-trigger"
        shortcut="mod+k"
        data-tip="Quick actions|Mod + K"
      >
        <span>Quick actions</span>
        <DialogShortcut className="key-hint" />
      </DialogTrigger>
      <DialogContent
        className="quick-actions-dialog"
        initialFocus={() => input.current}
        finalFocus={restoreFocus.current ? () => returnFocus.current : "none"}
      >
        <div className="quick-actions-heading">
          <DialogTitle>Quick actions</DialogTitle>
          <DialogClose
            className="ui-button text-button"
            aria-label="Close quick actions"
            data-tip="Close quick actions|Esc"
          >
            Esc
          </DialogClose>
        </div>
        <DialogDescription className="sr-only">
          Find a page or action. Use the arrow keys to choose and Enter to open.
        </DialogDescription>
        <Command
          key={session}
          autoHighlight
          onAction={(id) => {
            // Run after dismissal so dialog focus restoration cannot steal focus
            // from the editor (or a native file picker) opened by the action.
            chosenAction.current = actions.find((item) => item.id === id)?.run;
            restoreFocus.current = false;
            setOpen(false);
          }}
        >
          <CommandInput
            ref={input}
            className="quick-actions-input"
            aria-label="Find an action"
            placeholder="Where do you want to go?"
          />
          <CommandEmpty className="quick-actions-empty">
            No matching actions. Try “post” or “network”.
          </CommandEmpty>
          <CommandList className="quick-actions-list">
            {actions.map((action) => (
              <CommandItem
                key={action.id}
                value={action.id}
                label={action.label}
                keywords={action.keywords}
                className="quick-action"
                data-tip={
                  action.detail.length === 1
                    ? action.label + "|" + action.detail
                    : action.label
                }
              >
                <ActionIcon id={action.id} />
                <span>{action.label}</span>
                {action.detail.length === 1 ? (
                  <kbd>{action.detail}</kbd>
                ) : (
                  <small>{action.detail}</small>
                )}
              </CommandItem>
            ))}
          </CommandList>
        </Command>
        <div className="quick-actions-footer">
          <span>↑ ↓ to move</span>
          <span>↵ to open</span>
        </div>
      </DialogContent>
    </Dialog>
  );
}
