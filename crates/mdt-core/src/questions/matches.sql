-- Only current, public, shared questions belong in suggestions. Keep one row
-- per definition so that many reuses cannot occupy the entire search window.
-- Explicit integer keys remain stable across VACUUM.
CREATE TABLE IF NOT EXISTS question_terms(
    num INTEGER PRIMARY KEY, fingerprint TEXT UNIQUE NOT NULL, title TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS question_search USING fts5(
    title, tokenize='porter unicode61', prefix='2 3'
);
CREATE TRIGGER IF NOT EXISTS question_search_add AFTER INSERT ON question_terms BEGIN
    INSERT INTO question_search(rowid,title) VALUES(NEW.num,NEW.title);
END;
CREATE TRIGGER IF NOT EXISTS question_search_forget AFTER DELETE ON question_terms BEGIN
    DELETE FROM question_search WHERE rowid=OLD.num;
END;

CREATE TRIGGER IF NOT EXISTS question_terms_add AFTER UPDATE OF current ON question_docs
WHEN NEW.current=1 AND OLD.current IS NOT 1 AND NEW.pool<>NEW.id BEGIN
    INSERT INTO question_terms(fingerprint,title) VALUES(NEW.fingerprint,NEW.title)
        ON CONFLICT(fingerprint) DO NOTHING;
END;
-- question_forget clears current before deleting a signed question.
CREATE TRIGGER IF NOT EXISTS question_terms_remove AFTER UPDATE OF current ON question_docs
WHEN OLD.current=1 AND NEW.current IS NOT 1 AND OLD.pool<>OLD.id BEGIN
    DELETE FROM question_terms WHERE fingerprint=OLD.fingerprint AND NOT EXISTS(
        SELECT 1 FROM available_questions WHERE fingerprint=OLD.fingerprint AND current=1 AND pool<>id
    );
END;
