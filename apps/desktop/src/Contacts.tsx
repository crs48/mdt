import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Button } from "./components/ui";
type Summary = {
  contacts: number;
  emails: number;
  phones: number;
  public_handles: number;
};
export function Contacts() {
  const [summary, setSummary] = useState<Summary>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    void invoke<Summary>("contacts_status")
      .then((value) => {
        if (active) setSummary(value);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  async function importContacts() {
    setBusy(true);
    setError("");
    try {
      const path = await open({
        title: "Import contacts locally",
        filters: [{ name: "vCard contacts", extensions: ["vcf", "vcard"] }],
      });
      if (typeof path !== "string") return;
      const result = await invoke<{
        added: number;
        updated: number;
        duplicates: number;
        total: Summary;
      }>("import_contacts", { path });
      setSummary(result.total);
      setMessage(
        `${result.added} added, ${result.updated} updated, ${result.duplicates} already saved.`,
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="contacts">
      <h3>Contacts on this device</h3>
      <p>
        Import a vCard export from your address book. Phone numbers and emails
        stay in a separate private store on this device. They are not uploaded,
        published, or given to AI tools.
      </p>
      <Button disabled={busy} onClick={importContacts}>
        {busy ? "Importing…" : "Import contacts (.vcf)"}
      </Button>
      {summary ? (
        <p className="small">
          {summary.contacts} contacts · {summary.public_handles} public social
          handles saved locally
        </p>
      ) : null}
      {message ? (
        <p role="status" className="small">
          {message}
        </p>
      ) : null}
      {error ? (
        <p role="alert" className="small">
          {error}
        </p>
      ) : null}
      <p className="small">
        Private friend matching and “joined MDT” notifications are not available
        yet. We’re keeping private contact details out of the public tracker;
        ordinary phone and email hashes do not protect anonymity.
      </p>
    </section>
  );
}
