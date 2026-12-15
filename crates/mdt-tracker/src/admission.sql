-- Shared by SQLite and PostgreSQL. An in-flight write owns its slot until
-- projection commits or offline replay reconciles it with the archive.
CREATE TABLE IF NOT EXISTS pending_publications(
    id TEXT PRIMARY KEY, author TEXT NOT NULL, root TEXT NOT NULL, charge BIGINT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS pending_suppression
    ON pending_publications(author,root) WHERE charge=0;
CREATE TABLE IF NOT EXISTS withdrawal_credit(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1), records BIGINT NOT NULL, bytes BIGINT NOT NULL
);
INSERT INTO withdrawal_credit
SELECT 1, count(*), coalesce(sum(largest),0)
FROM (
    SELECT n.author,n.root,max(CASE WHEN n.status='withdrawal' THEN d.bytes ELSE 0 END) AS largest
    FROM revision_nodes n JOIN documents d ON n.id=d.id
    WHERE NOT EXISTS (SELECT 1 FROM withdrawal_credit)
    GROUP BY n.author,n.root
    HAVING min(CASE WHEN n.status='withdrawal' THEN 1 ELSE 0 END)=0
) AS grouped
WHERE largest>0
ON CONFLICT(singleton) DO NOTHING;

-- Initial usage comes from a complete list of current S3 media objects.
-- Each new verified digest gets one durable charge until offline replay.
CREATE TABLE IF NOT EXISTS s3_media_usage(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1), bytes BIGINT NOT NULL CHECK(bytes>=0)
);
CREATE TABLE IF NOT EXISTS s3_media_reservations(
    hash TEXT PRIMARY KEY
);
