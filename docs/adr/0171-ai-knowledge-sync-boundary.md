# ADR 0171: AI knowledge synchronization boundary

- Status: Accepted
- Date: 2026-12-26
- Scope: `keelshell-core` saved AI knowledge and future multi-device synchronization

## Context

KeelShell stores explicitly reviewed knowledge entries in the local state store. A
knowledge entry contains user-authored text, source metadata and a captured
connection identity. It is selected explicitly for an AI request and never grants
SSH, SFTP, terminal, MCP or model-provider authority.

The product roadmap needs a clear answer for future multi-device use. Copying the
current state file would also copy unrelated connection metadata and could make a
stale source look like current remote state. Reusing a saved connection identity
or host trust record on another device would create an implicit authorization
path.

## Decision

1. Local storage remains the default. No background synchronization, telemetry
   upload or automatic cloud account is introduced by the knowledge library.
2. A future sync feature will exchange only versioned knowledge documents through
   an explicit user action. Each document contains the entry identity, title,
   category, reviewed text, source label, source kind, capture timestamp and
   provenance digest. It excludes passwords, private keys, vault ciphertext,
   host-key pins, connection profiles, session identities, command history,
   terminal output outside the reviewed entry and provider credentials.
3. Import is a new local copy operation. The receiving device assigns its own
   local identity and revision. Existing entries are never silently overwritten.
   Duplicate or conflicting entries require an explicit review before a merge or
   replacement.
4. A synchronized entry is untrusted historical context. It may be attached to a
   new request only through the existing explicit selection and request-preview
   flow. It cannot reconnect to a host, restore SSH authorization, execute a
   command, approve a file action, create an MCP grant or resolve a provider
   credential.
5. Deletion and revocation are device-local until a future, separately reviewed
   tombstone protocol is specified. A device may remove an imported entry without
   affecting the source device.
6. Any future encrypted transport must use the authenticated vault or an
   equivalent user-controlled encryption boundary. A master password and plain
   text credentials must never be included in sync metadata.

## Consequences

- Cross-device knowledge can be designed without coupling it to connection or
  credential synchronization.
- Imported knowledge can be useful for context while preserving the existing
  explicit review and stale-source protections.
- A complete sync implementation still requires a versioned document format,
  conflict UI, encryption transport and independent interoperability tests.

## Rejected alternatives

- Copying the complete application state file would transfer unrelated
  connection and authorization metadata.
- Rebinding a document to a same-named host or profile would make historical
  context an implicit SSH authority.
- Background synchronization would violate the explicit-context and credential
  boundaries without a user-visible review step.
