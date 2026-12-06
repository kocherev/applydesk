# Workflow skills, not a server

ApplyDesk's workflow is versioned in [the ApplyDesk Agent Skill](../.agents/skills/applydesk-workflow/SKILL.md). The [packet instructions](../.agents/skills/applydesk-workflow/references/packet-instructions.txt) are plain text so the native app can embed the same checklist used by an external skill-capable assistant. The workflow covers source verification, fit, packets, manual application, and follow-up. It does not install software, carry user settings, authenticate to a provider, or enable access to an application board.

Why no MCP service for the preview? ApplyDesk already owns local state and provider consent. A static skill shares *how* to do the work without adding a process, socket, credentials, or another service that handles résumés. [Agent Skills](https://agentskills.io/specification) describes discovery and optional references; [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) are callable capabilities. Neither replaces the app's permission checks, data validation, or source tracking.

If a separate host needs live access later, first consider a local, opt-in, read-only adapter for a selected role: stable ID, employer URL, verified fields, and an explanation of fit. Do not expose whole-board reads, résumé access, credentials, writes, submission or messaging by default. A public repo and an installed binary are inspectable; keep secrets out of both. The app can show a short, source-backed explanation without displaying all scoring rules. Never use prompt secrecy as a privacy boundary.

## Maintaining the workflow

- Keep the generic skill free of personal names, links, schedules, contact information, logs, and credentials. Candidate facts belong only in the reviewed application input.
- Pass employer and candidate material as clearly separated data. Model instructions alone are not a security control: providers receive only the payload the user reviews, and draft output never changes application status or sends messages.
- Test with [synthetic acceptance cases](../.agents/skills/applydesk-workflow/references/acceptance-cases.md), including conflicting location requirements, duplicate sources, missing fields, and hostile form text. Record which behaviors were checked locally versus with a real provider.
