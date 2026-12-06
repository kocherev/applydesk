---
version: alpha
name: ApplyDesk
description: A native application workspace with a translucent sidebar and a quiet reading pane.
colors:
  background: "#F8F7F6"
  rail: "#ECEBE9"
  panel: "#FFFFFF"
  stroke: "#DCDAD7"
  ink: "#252725"
  secondary: "#535854"
typography:
  sans:
    fontFamily: Allo Variable Friendly
---

# ApplyDesk

## Window and material

The role list and stage filters share one sidebar. Selecting a role opens its document in place. The board uses that same sidebar and the full remaining width. At 1,160 points, the sidebar occupies 238 points and the centered role document is 648 points wide. Below 710 points of *available board width*, the five horizontal lanes become one scrolling list of stages. The minimum window is 740 × 590 points.

The 42-point title band reserves the system-reported inset for the native traffic lights and supports window dragging. The sidebar uses Rune’s system sidebar material, and the first-run window uses its Glass material over a transparent window. On macOS 26 and later, Glass uses AppKit’s glass view; earlier versions use Rune’s AppKit visual-effect fallback. The renderer uses a warm neutral fallback in a headless render. Role text sits on an opaque warm neutral; the welcome text sits on a nearly opaque card to keep the text steady against variable backdrops. A single hairline separates the sidebar and another separates the document toolbar. Selection uses a quiet neutral fill. Stage color appears in small marks and their labels.

## Copy

Keep only what helps someone act, understand a state, or give informed consent. Omit repeated headings, generic instructions, and rows with no data. Keep the actual source, actionable errors, and the exact sharing and submission boundaries.

## First run

The welcome window shows a read-only sample board alongside one primary action. “Find roles” opens the role-and-location search directly. “Open workspace” keeps the board empty, and “Try demo” uses fictional applications without writing workspace data. ChatGPT setup is visible but optional. Opening setup only presents the consent and connection choices; it does not authorize the account or transmit a résumé. No motion is required to read or act on the welcome screen. The native backdrop still needs a visual check against two materially different windows; a headless screenshot shows layout and fallback only.

## Reference

The reference is the light Agents Window in Cursor’s April 2026 launch footage. In the 1-second sidebar frame, scaled to 1,400 pixels wide, the window spans approximately x=26–1374, its sidebar ends at x=242, and its central text and bottom input occupy roughly x=495–1123. The side navigation is dense, the reading column stays narrow when the window grows, and account access sits at the bottom. These are measurements of compressed footage. The second launch clip shows a wider working pane beside an inspection pane and a narrow toolbar across each. [Launch announcement](https://cursor.com/blog/cursor-3) · [Sidebar footage](https://ptht05hbb1ssoooe.public.blob.vercel-storage.com/assets/blog/final-demo-agents-sidebar.mp4) · [Inspection frame](https://image.mux.com/MbzkSlxi00401DojnK02hRv5KvvG02gefbAVqlyXPrq02dUY/thumbnail.jpg?time=1&width=1400) · [Tiled layout release](https://cursor.com/changelog/3-1)

ApplyDesk uses a slightly wider sidebar for the employer below each title. Stage and outcome are compact controls below the role heading; choices expand inline only while editing. Application status and outcome are separate: the stage describes where you are in the process, and the outcome records what happened. The sidebar has 31-point navigation controls, 28-point stage headers and 38-point two-line role rows. The reading pane keeps posting dates inline and separates employer requirements with fine rules. The board uses flatter lanes and white role cards. All glyphs in the window are original outline paths drawn on a 20-point grid.

## Type and interaction

The font is Josh Puckett’s Allo from release v1.2.3. ApplyDesk embeds the upright Friendly cut, with roundness fixed at 50, weight variable from 100 to 900, and optical size variable from 9 to 32. Rune selects optical size from the text size. Body text is generally 12–15 points, secondary metadata 11–12, and the selected role title 28. The app ships one 963,052-byte desktop font, converted from the official Friendly WOFF2 with FontTools’ WOFF2 decompressor. The full upright variable TTF in the same release is 2,448,620 bytes. The desktop executable prints the embedded copyright notices and OFL with `--font-license`. [Official release](https://github.com/joshpuckett/allo/releases/tag/v1.2.3) · [Bundled license](assets/fonts/allo/OFL.txt)

| Asset | SHA-256 |
| --- | --- |
| Official release ZIP | `71f68f49bd98fdf3aeb7eccb85961e765ad7969d16782daeafd331ed9bd78d4a` |
| Official Friendly WOFF2 | `0ca6900e9b4458f89c01a9be02010ca8f5c621b886c3b3a565414c39a95cc5da` |
| Bundled Friendly TTF | `85a9eb81139d8ce9aa2c4b6fdc2391605e4801bbe74fdb63383ad35e946cf874` |

Repeated navigation changes the pane immediately. Tab reaches controls, Escape closes the active tool pane or dialog, ⌘F focuses role search and ⌘N opens Add role. Search, link import, work profile, provider setup, and role questions live in the workspace without dimming or blocking the sidebar. Only a consequential confirmation or the exact send review opens a sheet. The packet review sheet shows the text that would be sent to the provider. The separate send action requires an explicit press. The role stage and its submission confirmation remain separate actions.

## Visual and performance checks

A clean launch with an isolated data path rendered the same onboarding PNG as the named onboarding scene. A scripted run started there, opened the fictional demo, switched to the board, selected a card and opened its packet. The final accessibility tree exposed Copy packet. The compact-window test also edits profile evidence and checks keyboard dismissal and navigation. [Role screenshot](docs/images/queue.png) · [Board screenshot](docs/images/board.png)

Measurements below used an Apple M2 Mac, macOS 27.2.1, the same Rune revision and optimized Cargo profile. Each row reports the median of three runs alternating baseline commit `a35d624` and the redesign, with 60 forced frames at 1,160 × 740, scale 1. All 59 post-start frames in each run met 16.67 ms. At rest the real window draws on demand.

| View | First renderer frame before / after | Forced resting-frame p95 before / after |
| --- | --- | --- |
| Onboarding | 2.93 / 4.30 ms | 0.055 / 0.069 ms |
| Role | 8.66 / 7.99 ms | 0.105 / 0.090 ms |
| Board | 7.08 / 7.24 ms | 0.107 / 0.096 ms |
| Packet | 8.88 / 8.91 ms | 0.100 / 0.088 ms |
| Follow-up | — / 8.12 ms | — / 0.092 ms |

A second check timed pointer dispatch through the next committed layout, alternating between the board and a selected role 60 times. The median was 0.30 ms, p95 0.33 ms and maximum 3.04 ms. An instrumented native first launch reported 669 ms from process start to the initial view build, 677 ms to first presentation submission and 695 ms to GPU completion. The display was asleep. Window capture failed and Metal did not report an on-display timestamp, so neither compositor pixels nor physical input-to-display latency were verified.

To repeat the renderer checks, set `APPLYDESK_DATA_PATH` to a fresh temporary path and run:

```sh
cargo build --release --locked --features rune/tooling
target/release/applydesk --scene demo --size 1160x740 --scale 1 --frames 60 --snap /tmp/applydesk-demo.png
cargo test --release --locked --features rune/tooling
cargo test --release --locked --features rune/tooling measure_workspace_navigation -- --ignored --nocapture
```
