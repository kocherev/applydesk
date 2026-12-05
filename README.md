# ApplyDesk

A local macOS workbench for job applications, built in Rust with [Rune](https://github.com/anomalyco/rune).

A role you found, a packet that's ready, and an application you actually sent are different things. ApplyDesk keeps them separate so you can see what to do next.

![ApplyDesk application queue with fictional roles](docs/images/queue.png)

[See the Kanban board](docs/images/board.png).

## Get ApplyDesk

The [v0.1.0 release](https://github.com/kocherev/applydesk/releases/tag/v0.1.0) has a preview ZIP for Macs with Apple silicon. In **Apple menu → About This Mac**, look for an Apple chip. Download the macOS arm64 ZIP under **Assets**, double-click it in Finder, then drag **ApplyDesk** to **Applications**.

This preview has an ad hoc signature. macOS may block it because Apple has not notarized it. If that happens, keep the usual security settings and use the source build below, or wait for a release marked **notarized**.

## Your first application

1. Choose **Start fresh** to keep your own applications on this Mac. **Try fictional demo** lets you explore a sample board. Changes in the demo are temporary.
2. Choose **Add a role**. Search a public Greenhouse board, paste an exact Greenhouse job URL, or choose **Manual** and enter the employer, title and listing URL.
3. Open **Packet**. Add confirmed experience from your résumé or profile and any questions specific to the role. Choose **Copy packet** and review it in your editor. You can do this without an account.
4. Apply on the employer’s site yourself. After submitting, choose **Applied** and confirm. In **Follow-up**, save a contact and your next action. You can copy a draft and send it yourself when ready.

## Build from source

On macOS, install Xcode Command Line Tools and [rustup](https://rustup.rs). The first build downloads the pinned Rune revision and compiles its renderer.

```sh
git clone https://github.com/kocherev/applydesk.git
cd applydesk
cargo run --locked
```

## What stays on this Mac

Your board and notes are stored in `~/Library/Application Support/ApplyDesk/desk.json`. This is a local JSON file, not an encrypted vault. Public Greenhouse lookups send the employer and job identifiers, not your profile. ApplyDesk does not fill or submit employer forms and does not send follow-up messages.

For local development, set `APPLYDESK_DATA_PATH` to an absolute path for a separate workspace. The repository and demo contain fictional data.

## Optional ChatGPT connection

The core workflow does not require a sign-in. The experimental connection uses OpenAI’s [open-source plan sharing](https://developers.openai.com/siwc/token-sharing-open-source/sign-in), with tokens held in macOS Keychain. Only use **Send packet to ChatGPT** after reviewing the displayed packet. A recent native test run used synthetic credentials; a real eligible account has not yet been authorized in the test environment. There is no sync to ChatGPT or access to your chat history. See [account integration notes](docs/account-integration.md).

## Verify a build

Maintainers can reproduce the Apple Silicon ZIP and run its first-use checks. See the [macOS release guide](docs/macos-release.md) and [first-run acceptance checklist](docs/first-run.md).

```sh
cargo test --locked
```

Rune is pre-release. The manifest pins Rune and its required patches to the same Git commit, and the lockfile fixes dependency versions.

## License

MIT. Rune and other dependencies retain their upstream licenses.
