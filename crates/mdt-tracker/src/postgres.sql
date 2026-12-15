CREATE TABLE IF NOT EXISTS tracker_schema(version integer PRIMARY KEY);
INSERT INTO tracker_schema VALUES(1) ON CONFLICT DO NOTHING;
-- Version 1. Projections only; portable MDT files and receipts live in the archive.
CREATE TABLE IF NOT EXISTS tracker_control (
  singleton integer PRIMARY KEY CHECK(singleton=1), ready boolean NOT NULL DEFAULT true,
  budget_start bigint NOT NULL DEFAULT 0, budget_used bigint NOT NULL DEFAULT 0
);
INSERT INTO tracker_control(singleton) VALUES(1) ON CONFLICT DO NOTHING;
CREATE TABLE IF NOT EXISTS presence(author text PRIMARY KEY, issued bigint NOT NULL, expires bigint NOT NULL, data text NOT NULL);
CREATE INDEX IF NOT EXISTS presence_expiry ON presence(expires,author);
CREATE TABLE IF NOT EXISTS providers(post_id text NOT NULL, author text NOT NULL, PRIMARY KEY(post_id,author));
CREATE INDEX IF NOT EXISTS providers_author ON providers(author);
CREATE TABLE IF NOT EXISTS bindings(platform text NOT NULL, account text NOT NULL, author text NOT NULL, alias text, expires bigint NOT NULL, data text NOT NULL, PRIMARY KEY(platform,account,author));
CREATE INDEX IF NOT EXISTS binding_alias ON bindings(alias,expires);
CREATE INDEX IF NOT EXISTS binding_expiry ON bindings(expires);
CREATE TABLE IF NOT EXISTS documents(id text PRIMARY KEY, author text NOT NULL, created bigint NOT NULL, data text NOT NULL, bytes bigint NOT NULL, body tsvector NOT NULL);
CREATE INDEX IF NOT EXISTS documents_created ON documents(created DESC,id DESC);
CREATE INDEX IF NOT EXISTS documents_author_created ON documents(author,created DESC,id DESC);
CREATE INDEX IF NOT EXISTS documents_search ON documents USING gin(body);
CREATE TABLE IF NOT EXISTS public_attachments(
  post_id text NOT NULL, hash text NOT NULL, bytes bigint NOT NULL, mime text NOT NULL,
  manifest text NOT NULL, PRIMARY KEY(post_id,hash)
);
CREATE INDEX IF NOT EXISTS attachment_sizes ON public_attachments(hash,bytes DESC,post_id);
INSERT INTO public_attachments
  SELECT d.id,a->>'hash',(a->>'size')::bigint,a->>'mime',a::text
  FROM documents d CROSS JOIN LATERAL json_array_elements(d.data::json->'metadata'->'attachments') a
  WHERE NOT EXISTS (SELECT 1 FROM public_attachments);
CREATE TABLE IF NOT EXISTS revision_nodes(id text PRIMARY KEY, root text NOT NULL, author text NOT NULL, status text NOT NULL, reason text NOT NULL);
CREATE INDEX IF NOT EXISTS revision_roots ON revision_nodes(root,author,id);
CREATE INDEX IF NOT EXISTS withdrawal_roots ON revision_nodes(root,author,id) WHERE status='withdrawal';
CREATE TABLE IF NOT EXISTS revision_edges(child text NOT NULL,parent text NOT NULL,PRIMARY KEY(child,parent));
CREATE INDEX IF NOT EXISTS revision_parents ON revision_edges(parent,child);
CREATE TABLE IF NOT EXISTS revision_dependencies(child text NOT NULL,parent text NOT NULL,PRIMARY KEY(child,parent));
CREATE INDEX IF NOT EXISTS revision_dependents ON revision_dependencies(parent,child);
CREATE OR REPLACE VIEW withdrawn_posts AS SELECT n.id AS post_id,w.id AS withdrawal_id FROM revision_nodes n JOIN revision_nodes w ON w.root=n.root AND w.author=n.author WHERE w.status='withdrawal' AND n.status<>'withdrawal';
CREATE TABLE IF NOT EXISTS registry_usage(singleton integer PRIMARY KEY CHECK(singleton=1), peers bigint NOT NULL DEFAULT 0, providers bigint NOT NULL DEFAULT 0, bindings bigint NOT NULL DEFAULT 0, documents bigint NOT NULL DEFAULT 0, bytes bigint NOT NULL DEFAULT 0, last_gc bigint NOT NULL DEFAULT 0);
INSERT INTO registry_usage(singleton) VALUES(1) ON CONFLICT DO NOTHING;
CREATE TABLE IF NOT EXISTS provider_usage(author text PRIMARY KEY,entries bigint NOT NULL);

CREATE TABLE IF NOT EXISTS circle_mail(cursor BIGSERIAL PRIMARY KEY, inbox TEXT NOT NULL, slot TEXT NOT NULL, revision BIGINT NOT NULL, data TEXT NOT NULL, UNIQUE(inbox,slot));
CREATE INDEX IF NOT EXISTS mail_page ON circle_mail(inbox,cursor);
