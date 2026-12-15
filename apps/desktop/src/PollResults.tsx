import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { BadgeCheck, Check, Copy, FileDown, FileUp, Send } from "lucide-react";
import type { Post } from "./types";
import type { Question } from "./questionPages";

type Report = {
  id: string;
  author: string;
  name: string;
  created_at: number;
  respondents: number;
  counts: Record<string, number>;
  unresolved: number;
  question_ids: string[];
};

const reportBytes = 32 * 1024;

export const shareOf = (count: number, total: number) =>
  total ? Math.round((100 * count) / total) + "%" : "—";

export function PollResults({
  q,
  me,
  source,
  published,
}: {
  q: Question;
  me: string;
  source?: Post;
  published: () => void;
}) {
  const questionId = q.post.id;
  const asker = q.post.metadata.author;
  const [signer, trust] = useState(source?.metadata.author ?? asker);
  const [file, paste] = useState(source?.id ?? "");
  const [result, show] = useState<Report>();
  const [error, fail] = useState("");
  const [pending, wait] = useState(false);
  const [panel, view] = useState<"check" | "share">("check");
  const [signed, exportFile] = useState("");
  const [sent, posted] = useState<Post>();
  const [copied, copy] = useState(false);
  const [saved, save] = useState(false);
  const key = useRef(crypto.randomUUID());
  async function run(work: () => Promise<void>) {
    if (pending) return;
    wait(true);
    fail("");
    try {
      await work();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  const verify = () =>
    run(async () => {
      const expectedAuthor = signer.trim();
      const input = { questionId, expectedAuthor };
      const reportId = file.trim();
      const verified = await (/^[a-f0-9]{64}$/.test(reportId)
        ? invoke<Report>("read_poll_report", { ...input, reportId })
        : invoke<Report>("verify_poll_report", { ...input, file }));
      show(verified);
    });
  useEffect(() => {
    if (source) void verify();
  }, []);
  const displayDate = result && new Date(result.created_at * 1000);
  return (
    <section className="q-results" aria-busy={pending}>
      <nav className="q-tabs">
        <button
          aria-pressed={panel === "check"}
          onClick={() => {
            view("check");
            fail("");
          }}
        >
          Compare totals
        </button>
        <button
          aria-pressed={panel === "share"}
          onClick={() => {
            view("share");
            fail("");
          }}
        >
          Share my tally
        </button>
      </nav>
      {panel === "check" ? (
        <>
          {result ? (
            <>
              <div className="q-source">
                <BadgeCheck size={18} />
                Signed by {result.name} ·{" "}
                {result.author === asker ? "Question author" : "Peer"}
                <time>{displayDate?.toLocaleString()}</time>
              </div>
              <code>{result.author}</code>
              <details className="q-identity">
                <summary>
                  Report covers {result.question_ids.length}{" "}
                  {result.question_ids.length === 1 ? "post" : "posts"}
                </summary>
                {result.question_ids.map((id) => (
                  <code key={id}>{id}</code>
                ))}
              </details>
              <table>
                <thead>
                  <tr>
                    <th>Public respondents</th>
                    <th>Here · {q.total}</th>
                    <th>Peer · {result.respondents}</th>
                  </tr>
                </thead>
                <tbody>
                  {q.prompt.options.map((o) => (
                    <tr key={o.id}>
                      <td>{o.label}</td>
                      <td>
                        {q.counts[o.id]} · {shareOf(q.counts[o.id], q.total)}
                      </td>
                      <td>
                        {result.counts[o.id]} ·{" "}
                        {shareOf(result.counts[o.id], result.respondents)}
                      </td>
                    </tr>
                  ))}
                  <tr>
                    <td>Unresolved · excluded</td>
                    <td>{q.unresolved}</td>
                    <td>{result.unresolved}</td>
                  </tr>
                </tbody>
              </table>
              <p>
                The signature confirms the author. It can’t prove the tally is
                complete or accurate. Each device may see overlapping answers,
                so the counts stay separate.
              </p>
              <button
                onClick={() => {
                  trust(asker);
                  show(undefined);
                  paste("");
                }}
              >
                Check another report
              </button>
            </>
          ) : (
            <>
              <p>
                Check a signed snapshot without downloading individual answers.
                Choose a key you trust. The question author’s key is filled in
                by default.
              </p>
              <label>
                Expected signing key
                <input
                  aria-label="Expected signing key"
                  value={signer}
                  disabled={pending}
                  onChange={(e) => trust(e.target.value)}
                />
              </label>
              <textarea
                aria-label="Signed report"
                placeholder="Paste a signed .mdt report or a synced report ID"
                maxLength={reportBytes}
                disabled={pending}
                value={file}
                onChange={(e) => paste(e.target.value)}
              />
              <div className="q-submit">
                <label className="q-file">
                  <FileUp size={15} /> Open .mdt
                  <input
                    type="file"
                    accept=".mdt"
                    disabled={pending}
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      e.target.value = "";
                      if (f)
                        void run(async () => {
                          if (f.size > reportBytes)
                            throw Error("Report exceeds 32 KiB");
                          paste(await f.text());
                        });
                    }}
                  />
                </label>
                <button
                  className="q-primary"
                  disabled={pending || !file.trim() || !signer.trim()}
                  onClick={verify}
                >
                  Check signature
                </button>
              </div>
            </>
          )}
        </>
      ) : (
        <>
          <p>
            {q.prompt.scope === "shared"
              ? `Count each respondent once across ${q.instances} matching ${q.instances === 1 ? "post" : "posts"} on this device.`
              : "Count only answers to this post on this device."}{" "}
            The report includes the post IDs, counts, your name, public key and
            signing time. Individual answers stay out of the report.
          </p>
          <code>{me}</code>
          <div className="q-report-actions">
            <button
              disabled={pending}
              onClick={() =>
                run(async () => {
                  save(
                    await invoke<boolean>("save_poll_report", { questionId }),
                  );
                })
              }
            >
              {saved ? <Check size={15} /> : <FileDown size={15} />}
              {saved ? "Saved .mdt" : "Save .mdt"}
            </button>
            <button
              disabled={pending}
              onClick={() =>
                run(async () => {
                  const text = await invoke<string>("sign_poll_report", {
                    questionId,
                  });
                  exportFile(text);
                  try {
                    await navigator.clipboard.writeText(text);
                    copy(true);
                  } catch {
                    fail("Select the signed text below to copy it.");
                  }
                })
              }
            >
              {copied ? <Check size={15} /> : <Copy size={15} />}
              {copied ? "Copied" : "Copy signed text"}
            </button>
            <button
              disabled={pending || !!sent}
              onClick={() =>
                run(async () => {
                  const post = await invoke<Post>("publish_poll_report", {
                    questionId,
                    idempotencyKey: key.current,
                  });
                  posted(post);
                  published();
                })
              }
            >
              <Send size={14} />
              {sent ? "Published" : "Publish as public reply"}
            </button>
          </div>
          {sent && (
            <>
              <small>Synced peers can check this report ID</small>
              <code>{sent.id}</code>
            </>
          )}
          {signed && (
            <textarea
              readOnly
              aria-label="Signed .mdt"
              value={signed}
              onFocus={(e) => e.target.select()}
            />
          )}
        </>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
