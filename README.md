# ApplyDesk

A local macOS workbench for job applications, built in Rust with [Rune](https://github.com/anomalyco/rune).

A role you found, a packet that's ready, and an application you actually sent are different things. ApplyDesk keeps them separate so you can see what to do next.

![ApplyDesk application packet with fictional evidence](docs/images/queue.png)

[See the application board](docs/images/board.png) · [See first-run setup](docs/images/first-run.png).

## Get ApplyDesk

The previous [v0.1.0 release](https://github.com/kocherev/applydesk/releases/tag/v0.1.0) has a preview ZIP for Macs with Apple silicon. It does not include the features described on this development branch. In **Apple menu → About This Mac**, look for an Apple chip. Download the macOS arm64 ZIP under **Assets**, double-click it in Finder, then drag **ApplyDesk** to **Applications**.

This preview has an ad hoc signature. macOS may block it because Apple has not notarized it. If that happens, keep the usual security settings and use the source build below, or wait for a release marked **notarized**.

## Your first application

1. Choose **Find my first role** to go directly to search, **Open workspace** to start with the tracker, or **Try demo** to explore fictional roles. No account is required.
2. Choose **Find roles** and enter a title and location. Discovery checks eight public employer boards: Cloudflare, Datadog, Duolingo, Figma, Linear, Notion, Ramp and Stripe. Save your role and location as search defaults. It is not a market-wide search. You can also paste a Greenhouse or Ashby job link or use **Manual** for any posting.
3. Open **Work profile** to add a résumé. Choose a PDF, paste text, or save a LinkedIn URL and enter a few facts about your work. The app does not read your LinkedIn history from a URL. You can skip this and still track jobs.
4. Open **Overview** to check the source, employer text, dates, and why the listing appeared for your search. **Ask about this role** is an optional one-question review; it sends only the reviewed job details, search preferences and your question. In **Packet**, review the employer’s questions and evidence you want to use. Copy it yourself or connect a provider and approve one draft request.
5. Apply on the employer’s site yourself. Mark **Applied** once you've submitted. Save follow-up notes and record outcomes on the same role.

## Build from source

On macOS, install Xcode Command Line Tools and [rustup](https://rustup.rs). The first build downloads the pinned Rune revision and compiles its renderer.

```sh
git clone https://github.com/kocherev/applydesk.git
cd applydesk
cargo run --locked
```

## What stays on this Mac

Your board and notes are stored in `~/Library/Application Support/ApplyDesk/desk.json`. This is a local JSON file, not an encrypted vault. Public employer board lookups send source identifiers, not your résumé, role search or location. PDF extraction runs locally. When you explicitly approve a provider request, it receives the previewed text. ApplyDesk does not fill or submit employer forms and does not send follow-up messages.

For local development, set `APPLYDESK_DATA_PATH` to an absolute path for a separate workspace. The repository and demo contain fictional data.

## Optional drafting connections

The core workflow does not require a sign-in. The experimental connection uses OpenAI’s [open-source plan sharing](https://developers.openai.com/siwc/token-sharing-open-source/sign-in), with tokens held in macOS Keychain. Only use **Send packet to ChatGPT** after reviewing the displayed packet. A recent native test run used synthetic credentials; a real eligible account has not yet been authorized in the test environment. There is no sync to ChatGPT or access to your chat history. See the [ChatGPT notes](docs/account-integration.md). Claude API is a separate option using a [Console developer key](docs/claude-api.md) and separate billing. You can also copy a packet into Claude in your own browser. Gmail isn’t connected in this preview.

## How ApplyDesk handles fit

The [workflow skill](.agents/skills/applydesk-workflow/SKILL.md) keeps decisions grounded in the listing and your confirmed experience. Location and date claims come from the public listing. “Verify eligibility” means the listing was unclear, not that you are eligible. Drafts never change a role to Applied.

## Verify a build

Maintainers can reproduce the Apple Silicon ZIP and run its first-use checks. See the [macOS release guide](docs/macos-release.md) and [first-run acceptance checklist](docs/first-run.md).

```sh
cargo test --locked
```

Rune is pre-release. The manifest pins Rune and its required patches to the same Git commit, and the lockfile fixes dependency versions.

## License

MIT. [Allo](assets/fonts/allo/OFL.txt) ships under the SIL Open Font License. Rune and other dependencies retain their upstream licenses.
