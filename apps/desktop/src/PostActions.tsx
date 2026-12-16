import { useRef, useState, type ReactNode } from "react";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@ui-sdk/react/menu";
import { Button } from "./components/ui";
import { Revisions } from "./Revisions";
import type { Post } from "./types";

export function PostActions({
  post,
  author,
  following,
  disabled,
  onExport,
  onFollow,
  onSaved,
  onConnect,
  onTalk,
  children,
}: {
  post: Post;
  author: string;
  following: boolean;
  disabled: boolean;
  onExport: () => Promise<void>;
  onFollow: () => Promise<void>;
  onSaved: () => Promise<void>;
  onConnect?: () => void;
  onTalk?: () => void;
  children: ReactNode;
}) {
  const [details, setDetails] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  return (
    <div className="post-actions">
      <div className="post-footer">
        {children}
        {post.metadata.revision && <span className="muted small">Edited</span>}
        <Menu>
          <MenuTrigger
            ref={more}
            className="ui-button text-button post-more"
            aria-label={`More actions for ${post.metadata.name}’s post`}
          >
            <svg
              width="20"
              height="20"
              viewBox="0 0 24 24"
              fill="currentColor"
              aria-hidden="true"
            >
              <circle cx="5" cy="12" r="1.5" />
              <circle cx="12" cy="12" r="1.5" />
              <circle cx="19" cy="12" r="1.5" />
            </svg>
          </MenuTrigger>
          <MenuContent className="post-menu">
            {onTalk && (
              <MenuItem value="talk" disabled={disabled} onSelect={onTalk}>
                Want to talk about this?
              </MenuItem>
            )}
            {onConnect && (
              <MenuItem
                value="connect"
                disabled={disabled}
                onSelect={onConnect}
              >
                Connect privately
              </MenuItem>
            )}
            <MenuItem value="details" onSelect={() => setDetails(true)}>
              Details & history
            </MenuItem>
            <MenuItem value="export" disabled={disabled} onSelect={onExport}>
              Export signed post…
            </MenuItem>
            {post.metadata.author !== author && (
              <MenuItem value="follow" disabled={disabled} onSelect={onFollow}>
                {following ? "Unfollow" : "Follow"} {post.metadata.name}
              </MenuItem>
            )}
          </MenuContent>
        </Menu>
      </div>
      {details && (
        <section className="post-details" aria-label="Post details">
          <div className="post-details-heading">
            <strong>Signature verified</strong>
            <Button
              variant="ghost"
              onClick={() => {
                setDetails(false);
                more.current?.focus({ preventScroll: true });
              }}
            >
              Close details
            </Button>
          </div>
          <p className="small">
            This key signed the content. A signature does not verify a
            real-world identity or the truth of a post.
          </p>
          <small>Author key</small>
          <code className="post-author-key">{post.metadata.author}</code>
          <small>Post ID</small>
          <code className="post-author-key" style={{ userSelect: "all" }}>
            {post.id}
          </code>
          <Revisions
            post={post}
            author={author}
            onSaved={onSaved}
            initiallyOpen
          />
        </section>
      )}
    </div>
  );
}
