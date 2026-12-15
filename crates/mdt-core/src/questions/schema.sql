-- Disposable projection. All authority remains in the signed files and the
-- public log. Invalidation is transactional, including when replaying a journal.
CREATE TABLE IF NOT EXISTS question_pending(id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS question_docs(
    id TEXT PRIMARY KEY, author TEXT NOT NULL, created INTEGER NOT NULL,
    parent TEXT, root TEXT NOT NULL, title TEXT, prompt TEXT, ballot TEXT,
    current INTEGER -- NULL unless a public, verified, unblocked prompt
);
CREATE INDEX IF NOT EXISTS questions_recent ON question_docs(created DESC,id DESC) WHERE current;
CREATE INDEX IF NOT EXISTS questions_by_author ON question_docs(author,created DESC,id DESC) WHERE current;
CREATE INDEX IF NOT EXISTS question_authors ON question_docs(author,root);
CREATE INDEX IF NOT EXISTS question_roots ON question_docs(root);
CREATE INDEX IF NOT EXISTS answer_roots ON question_docs(parent,author) WHERE id=root AND ballot IS NOT NULL;
CREATE TABLE IF NOT EXISTS question_changed(root TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS question_dirty(question TEXT, author TEXT, PRIMARY KEY(question,author)) WITHOUT ROWID;

-- Retain *all* public heads of a valid answer root, even a malformed edit.
-- Only unambiguous slots have an id. Choice IDs are stored in sorted order.
CREATE TABLE IF NOT EXISTS question_heads(question TEXT, author TEXT, id TEXT, PRIMARY KEY(question,author,id)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS question_slots(
    question TEXT, author TEXT, id TEXT, choices TEXT, featured INTEGER,
    PRIMARY KEY(question,author)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS slots_by_author ON question_slots(author,question) WHERE id IS NOT NULL;
CREATE TABLE IF NOT EXISTS question_totals(question TEXT PRIMARY KEY, total INTEGER NOT NULL, unresolved INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS question_counts(question TEXT, choice TEXT, votes INTEGER NOT NULL, PRIMARY KEY(question,choice)) WITHOUT ROWID;

CREATE TRIGGER IF NOT EXISTS question_count AFTER INSERT ON question_slots BEGIN
    INSERT INTO question_totals VALUES(NEW.question,NEW.id IS NOT NULL,NEW.id IS NULL)
    ON CONFLICT(question) DO UPDATE SET total=total+excluded.total, unresolved=unresolved+excluded.unresolved;
    INSERT INTO question_counts SELECT NEW.question,value,1 FROM json_each(NEW.choices) WHERE true
    ON CONFLICT(question,choice) DO UPDATE SET votes=votes+1;
END;
CREATE TRIGGER IF NOT EXISTS question_uncount AFTER DELETE ON question_slots BEGIN
    UPDATE question_totals SET total=total-(OLD.id IS NOT NULL), unresolved=unresolved-(OLD.id IS NULL) WHERE question=OLD.question;
    UPDATE question_counts SET votes=votes-1 WHERE question=OLD.question AND choice IN (SELECT value FROM json_each(OLD.choices));
END;

-- The initial backfill and new inserts inspect only possible markers.
CREATE TRIGGER IF NOT EXISTS question_queue AFTER INSERT ON posts
WHEN instr(NEW.data,'<!--mdt-question:') OR instr(NEW.data,'<!--mdt-answer:') BEGIN
    INSERT OR IGNORE INTO question_pending VALUES(NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS question_forget AFTER DELETE ON posts BEGIN
    DELETE FROM question_pending WHERE id=OLD.id;
    INSERT OR IGNORE INTO question_changed SELECT root FROM question_docs WHERE id=OLD.id;
    INSERT OR IGNORE INTO question_dirty SELECT parent,author FROM question_docs
        WHERE id=OLD.id AND id=root AND ballot IS NOT NULL;
    DELETE FROM question_docs WHERE id=OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS question_new_answer AFTER INSERT ON question_docs
WHEN NEW.id=NEW.root AND NEW.ballot IS NOT NULL BEGIN
    INSERT OR IGNORE INTO question_dirty VALUES(NEW.parent,NEW.author);
END;
-- Handles answers arriving before their exact question version.
CREATE TRIGGER IF NOT EXISTS question_new_prompt AFTER INSERT ON question_docs WHEN NEW.prompt IS NOT NULL BEGIN
    INSERT OR IGNORE INTO question_changed VALUES(NEW.root);
    INSERT OR IGNORE INTO question_dirty SELECT parent,author FROM question_docs
        WHERE parent=NEW.id AND id=root AND ballot IS NOT NULL;
END;
-- Only re-evaluate the affected roots after a change of status, public
-- visibility or block list. Ordinary discussion does not grow either queue.
CREATE TRIGGER IF NOT EXISTS question_revision AFTER UPDATE OF status ON revision_nodes
WHEN EXISTS(SELECT 1 FROM question_docs WHERE root=NEW.root) BEGIN
    INSERT OR IGNORE INTO question_changed VALUES(NEW.root);
END;
CREATE TRIGGER IF NOT EXISTS question_public AFTER INSERT ON public_log BEGIN
    INSERT OR IGNORE INTO question_changed SELECT n.root FROM revision_nodes n
        WHERE n.id=NEW.post_id AND EXISTS(SELECT 1 FROM question_docs WHERE root=n.root);
END;
CREATE TRIGGER IF NOT EXISTS question_private AFTER DELETE ON public_log BEGIN
    INSERT OR IGNORE INTO question_changed SELECT n.root FROM revision_nodes n
        WHERE n.id=OLD.post_id AND EXISTS(SELECT 1 FROM question_docs WHERE root=n.root);
END;
CREATE TRIGGER IF NOT EXISTS question_block AFTER INSERT ON blocked BEGIN
    INSERT OR IGNORE INTO question_changed SELECT root FROM question_docs WHERE author=NEW.author;
END;
CREATE TRIGGER IF NOT EXISTS question_unblock AFTER DELETE ON blocked BEGIN
    INSERT OR IGNORE INTO question_changed SELECT root FROM question_docs WHERE author=OLD.author;
END;

-- A private edit cannot suppress a public head. Keep older question versions
-- addressable: an answer is bound to the exact id, never to mutable wording.
CREATE VIEW IF NOT EXISTS question_public_posts AS
    SELECT n.id,n.root,n.author,NOT EXISTS(
        SELECT 1 FROM revision_edges e JOIN revision_nodes c ON c.id=e.child
        JOIN public_log cl ON cl.post_id=c.id WHERE e.parent=n.id AND c.status='verified'
    ) AS current
    FROM revision_nodes n JOIN public_log l ON l.post_id=n.id JOIN public_log rl ON rl.post_id=n.root
    WHERE n.status='verified'
        AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=n.author)
        AND NOT EXISTS(SELECT 1 FROM revision_nodes w WHERE w.root=n.root AND w.author=n.author AND w.status='withdrawal');
CREATE VIEW IF NOT EXISTS available_questions AS
    SELECT id,author,created,title,prompt,current FROM question_docs WHERE current IS NOT NULL;
