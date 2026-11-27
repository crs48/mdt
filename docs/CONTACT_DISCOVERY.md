# Contact discovery without publishing private identifiers

MDT's public tracker may index Bluesky DIDs and public handles, X numeric account IDs and public handle aliases, MDT signing keys, and signed expiring peer availability. It must not accept address books, phone numbers, email addresses, or ordinary hashes of those private identifiers.

## Why plain hashing is insufficient

Phone numbers have a small, guessable input space. An attacker can hash candidate numbers and compare them with a directory; leaked email address lists create a similar attack. A shared salt does not prevent enumeration. A per-user random salt prevents straightforward cross-account matching. A secret server-side HMAC reduces database-only leakage, but the server can still test candidate identifiers. These are different threat models, not anonymity guarantees. [Signal's discussion of contact discovery](https://signal.org/blog/contact-discovery/).

## Proposed flow

Import contacts locally with explicit address-book access or a selected contact export. Keep raw identifiers in a separate local store, outside public posts, tracker payloads, telemetry, and AI tools. Public social handles attached to those contacts may be resolved through the public identity tracker. Only verified account mappings count as matches; names or unsalted handle hashes are insufficient ownership proofs.

Private contact discovery should be a separate, opt-in service. It needs a reviewed private-set-intersection design with oblivious evaluation, verified enrollment of the user's own identifier, anti-enumeration limits, revocation, and independent evaluation of the threat model. A VOPRF lets a client obtain a keyed result without disclosing its input to the evaluating server, and verify consistent evaluation. RFC 9497 defines that primitive; it does **not** by itself provide a complete safe contact-discovery system. [RFC 9497](https://www.rfc-editor.org/rfc/rfc9497.html).

```mermaid
flowchart TD
  Contacts[Contacts on device] --> Local[Normalize and retain locally]
  Local -->|public social handles only| Public[Public identity tracker]
  Local -->|blinded private inputs| Evaluator[Private evaluation service]
  Evaluator -->|oblivious results| Client[Client matching step]
  Enrollment[Opt-in verified enrollment] --> Directory[Private discovery directory]
  Directory -->|reviewed PSI protocol| Client
  Client --> Diff[Compare with previous local matches]
  Public --> Diff
  Diff --> Notify[Local notification: a contact joined]
```

The tracker should not learn who is in whose address book. Keep the joined-contact watch list on the device, periodically reconcile matches, and generate a local notification only once per new match. Polling means notifications can be delayed while the device is offline. Avoid uploading one subscription per contact; that would disclose the social graph. Mobile background scheduling and generic wakeups require separate platform work.

Discoverability is a separate user choice from importing contacts. A person must opt in before another user's knowledge of their email or phone number can reveal their MDT account. Enrollment needs proof that the person controls that identifier, with an expiry/reverification policy for recycled numbers. Do not treat social login as proof of email or phone ownership.

## Limits that must remain explicit

- Someone who already knows a discoverable identifier can learn it is registered; that is the feature. Absolute anonymity and contact matching are incompatible in that sense.
- A VOPRF alone does not stop online guessing. Enrollment and lookup quotas are necessary, but accounts and quotas can be abused.
- If an evaluator possesses the key and the directory, it may enumerate candidates. Separate operational roles or a stronger protocol are needed for protection against the service operator; collusion and compromised clients remain part of the analysis.
- Verification providers may see the user's own identifier during enrollment. That is different from exposing everyone's address book and must be explained before enrollment.
- Device compromise can expose local contacts and matches. Contact hashes must not be presented as local encryption.

## Delivery status

- [x] Establish a hard boundary: no private identifiers or ordinary hashes in the public tracker design.
- [x] Separate public social identity discovery from private contact matching.
- [x] Local vCard 3.0/4.0 import, bounded parsing, deduplication, and separate private storage.
- [ ] Native address-book permission and live synchronization.
- [ ] Audited private discovery protocol and service, with verified opt-in enrollment.
- [ ] Local match persistence, deduplicated join notifications, and background refresh.

The Profile tab imports a selected `.vcf` file up to 10 MiB / 10,000 contacts. The CLI offers `import-contacts FILE` (512 KiB input limit) and `contacts-status`, including through the running app. Summaries contain counts, not private identifiers. Email/phone strings are preserved locally; discovery normalization and identifier verification are deliberately not guessed.

Private discovery is not implemented yet. Do not ship a SHA-256 directory as a temporary substitute, or label a mock matching service as privacy preserving.
