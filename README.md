# ApplyDesk

A local macOS workbench for job applications, built in Rust with [Rune](https://github.com/anomalyco/rune).

A role you found, a packet that's ready, and an application you actually sent are different things. ApplyDesk keeps them separate so you can see what to do next.

![ApplyDesk application queue with fictional roles](docs/images/queue.png)

[See the Kanban board](docs/images/board.png).

## Try it

Requires macOS, Xcode Command Line Tools, and [rustup](https://rustup.rs). The first build downloads the pinned Rune revision and compiles its renderer.

```sh
git clone https://github.com/kocherev/applydesk.git
cd applydesk
cargo run --locked
```

Choose **Start fresh** for a blank board or **Try fictional demo** to see an example. Demo links do not lead to real employers.

1. Browse a public Greenhouse board by keyword or paste an exact job URL. A job import shows available posting dates and the employer’s listed questions. For other sites, save the role manually.
2. Add experience you can verify and notes about why the role fits. Copy a Markdown packet for drafting and reviewing answers.
3. Open the employer's site, verify the live form, and apply yourself. Move the role to **Applied** only after you submit it.
4. Use the board to see where each role stands. Add follow-up notes or a date for the people you want to contact.

## What stays on this Mac

Your board and notes are stored in `~/Library/Application Support/ApplyDesk/desk.json`. This is a local JSON file, not an encrypted vault. Public Greenhouse lookups send the employer and job identifiers, not your profile. ApplyDesk does not fill or submit employer forms and does not send follow-up messages.

For local development, set `APPLYDESK_DATA_PATH` to an absolute path for a separate workspace. The repository and demo contain fictional data.

## Optional ChatGPT connection

The core workflow does not require a sign-in. The experimental connection uses OpenAI’s [open-source plan sharing](https://developers.openai.com/siwc/token-sharing-open-source/sign-in), with tokens held in macOS Keychain. Only use **Send packet to ChatGPT** after reviewing the displayed packet. A recent native test run used synthetic credentials; a real eligible account has not yet been authorized in the test environment. There is no sync to ChatGPT or access to your chat history. See [account integration notes](docs/account-integration.md).

## Verify a build

```sh
cargo test --locked
```

Rune is pre-release. The manifest pins Rune and its required patches to the same Git commit, and the lockfile fixes dependency versions.

## License

MIT. Rune and other dependencies retain their upstream licenses.
