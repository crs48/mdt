-- Disposable projection. All authority remains in the signed files and the
-- public log. Invalidation is transactional, including when replaying a journal.
CREATE TABLE IF NOT EXISTS question_pending(id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS question_docs(
    id TEXT PRIMARY KEY, author TEXT NOT NULL, created INTEGER NOT NULL,
    parent TEXT, root TEXT NOT NULL, title TEXT, prompt TEXT, ballot TEXT,
    written BLOB, fingerprint TEXT, pool TEXT,
    current INTEGER -- NULL unless a public, verified, unblocked prompt
);
CREATE INDEX IF NOT EXISTS questions_recent ON question_docs(created DESC,id DESC) WHERE current;
CREATE INDEX IF NOT EXISTS questions_by_author ON question_docs(author,created DESC,id DESC) WHERE current;
CREATE INDEX IF NOT EXISTS question_authors ON question_docs(author,root);
CREATE INDEX IF NOT EXISTS question_roots ON question_docs(root);
CREATE INDEX IF NOT EXISTS answer_roots ON question_docs(parent,author) WHERE id=root AND ballot IS NOT NULL;
CREATE INDEX IF NOT EXISTS questions_fingerprint ON question_docs(
    fingerprint,json_extract(prompt,'$.reuse_of') IS NOT NULL,created,id
) WHERE current=1 AND pool<>id;
CREATE INDEX IF NOT EXISTS questions_pool ON question_docs(pool,current DESC,created DESC,id DESC) WHERE current IS NOT NULL;
CREATE INDEX IF NOT EXISTS questions_pool_author ON question_docs(pool,author,current DESC,created DESC,id DESC) WHERE current IS NOT NULL;
CREATE INDEX IF NOT EXISTS answers_pool_author ON question_docs(pool,author,parent) WHERE id=root AND ballot IS NOT NULL;
CREATE TABLE IF NOT EXISTS question_changed(root TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS question_pools(
    pool TEXT PRIMARY KEY, askers INTEGER NOT NULL, instances INTEGER NOT NULL
) WITHOUT ROWID;
-- In these derived tables "question" is the pool key. Each signed reply
-- still points at its exact parent and inherits eligibility only from it.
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

-- Index the checked metadata projection. Prose and comments have no voting semantics.
CREATE TRIGGER IF NOT EXISTS question_queue_v5 AFTER INSERT ON posts
WHEN json_extract(NEW.data,'$.metadata.interaction.kind') IN ('question','answer') BEGIN
    INSERT OR IGNORE INTO question_pending VALUES(NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS question_forget AFTER DELETE ON posts BEGIN
    DELETE FROM question_pending WHERE id=OLD.id;
    INSERT OR IGNORE INTO question_changed SELECT root FROM question_docs WHERE id=OLD.id;
    INSERT OR IGNORE INTO question_dirty SELECT pool,author FROM question_docs
        WHERE id=OLD.id AND id=root AND ballot IS NOT NULL AND pool IS NOT NULL;
    UPDATE question_docs SET current=NULL WHERE id=OLD.id AND current IS NOT NULL;
    DELETE FROM question_docs WHERE id=OLD.id;
END;
-- Cache the pool on eligible answer roots. Resolving one author's slot
-- then costs work proportional to their answers, regardless of copy count.
CREATE TRIGGER IF NOT EXISTS question_new_answer AFTER INSERT ON question_docs
WHEN NEW.ballot IS NOT NULL BEGIN
    INSERT OR IGNORE INTO question_changed VALUES(NEW.root);
    UPDATE question_docs SET pool=(SELECT pool FROM available_questions WHERE id=NEW.parent)
        WHERE id=NEW.id AND id=root;
END;
CREATE TRIGGER IF NOT EXISTS question_new_prompt AFTER INSERT ON question_docs WHEN NEW.prompt IS NOT NULL BEGIN
    INSERT OR IGNORE INTO question_changed VALUES(NEW.root);
END;
-- Handles replies arriving first, blocks, withdrawals and restored visibility.
-- A newer revision leaves the previous version and its answers addressable.
CREATE TRIGGER IF NOT EXISTS question_visibility AFTER UPDATE OF current ON question_docs
WHEN (OLD.current IS NULL) <> (NEW.current IS NULL) BEGIN
    -- Count every visible version, but only one asker per signing key.
    -- Each EXISTS checks a single (pool, author) prefix of questions_pool_author.
    INSERT INTO question_pools SELECT NEW.pool,1,1 WHERE OLD.current IS NULL
        ON CONFLICT(pool) DO UPDATE SET instances=instances+1,askers=askers+(
            NOT EXISTS(SELECT 1 FROM available_questions
                       WHERE pool=NEW.pool AND author=NEW.author AND id<>NEW.id)
        );
    UPDATE question_pools SET instances=instances-1,askers=askers-(
        NOT EXISTS(SELECT 1 FROM available_questions WHERE pool=OLD.pool AND author=OLD.author)
    ) WHERE NEW.current IS NULL AND pool=OLD.pool;
    DELETE FROM question_pools WHERE pool=OLD.pool AND instances=0;
    UPDATE question_docs SET pool=CASE WHEN NEW.current IS NOT NULL THEN NEW.pool END
        WHERE parent=NEW.id AND id=root AND ballot IS NOT NULL;
END;
CREATE TRIGGER IF NOT EXISTS question_membership AFTER UPDATE OF pool ON question_docs
WHEN OLD.pool IS NOT NEW.pool BEGIN
    INSERT OR IGNORE INTO question_dirty SELECT OLD.pool,OLD.author WHERE OLD.pool IS NOT NULL;
    INSERT OR IGNORE INTO question_dirty SELECT NEW.pool,NEW.author WHERE NEW.pool IS NOT NULL;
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
    SELECT id,author,created,title,prompt,current,pool,fingerprint FROM question_docs WHERE current IS NOT NULL;
