# First-run acceptance

Use this checklist on the integrated release candidate. It describes the intended experience. The v0.1 preview supports manual entry, Greenhouse discovery, reusable evidence, a fictional demo, packets and follow-up. The integrated candidate adds a work profile, independent provider options and application outcomes. Run these checks on the exact revision before releasing.

## A first packet without an account

On a clean workspace, with the network disconnected, choose **Open workspace** for the local tracker. **Try demo** opens a separate, clearly labeled sample. Leave the demo after editing a card. The real board must still be empty. Starting fresh and quitting immediately should reopen the chosen workspace next time. Opening an existing board must preserve its roles and notes.

| Step | Action | Pass condition |
| --- | --- | --- |
| Search first | Choose **Find my first role** in a new workspace. Enter a title and location, then save defaults. | Search opens directly with keyboard focus. After relaunch both defaults are prefilled, without a provider account or network request. |
| Choose tools | Skip sign-in and continue locally. | The user can add a role immediately. Optional drafting tools can be configured later from the workspace. |
| Choose profile evidence | Use a résumé excerpt or choose a LinkedIn profile URL and type two facts. Also try **Skip for now**. | Show exactly which text will be saved. A URL records a reference. A user can paste facts without logging into LinkedIn. Pasting résumé text works without a file upload. If a file chooser is offered, cancelling it leaves the text-entry path available. |
| Add a role | Manually add “Support engineer” at “Example Studio,” with the URL `https://example.org/jobs/42`. | One card appears in Found. If a user starts with an unsupported or closed posting, keep their input and offer manual entry. A board search with zero matches offers retry or manual entry. |
| Check where a role came from | Search and add one live employer result. | Employer posting link, match context and published or unknown dates remain visible. Location matches do not claim real-world eligibility. |
| Review the packet | Add “Wrote six help articles” as confirmed experience and “Ask about weekend coverage” as the role note. Open the packet. | Verify title, URL, the six articles and the question. Unknown achievements, results, dates and qualifications stay blank or flagged. Only selected evidence appears. |
| Approve one action | Copy the reviewed packet. If a drafting provider is connected, separately preview and confirm one request. | Local copy works offline. Closing the provider preview sends nothing. A successful draft is copyable for review and editing, with no change to application status. The user reviews every claim before using it. |
| Track the application | Move to Ready. Open Applied and cancel once, then confirm after a simulated manual submission. | Ready and cancel preserve the previous state and submission date. Confirmation alone records Applied and the submission date. Opening an employer URL leaves the status unchanged. |
| Follow up | Record “Sam (fictional)” and “Thursday — send work sample”. Reopen the app and copy the follow-up draft. | The same role, contact, date or next action, and application state appear after restart. Copying the draft sends no message. |
| Track an outcome | Record Offer. On separate fictional applications record Accepted and Declined, then relaunch. | The board distinguishes an open offer, an accepted offer and a declined offer. Each outcome belongs to its role. Recording an offer keeps the existing Kanban stage and submission date. An employer rejection stays distinct from an offer the applicant declines. |

Repeat the profile step with résumé-only and LinkedIn-plus-facts inputs. Review the saved evidence, edit one fact, remove another and inspect the next packet. A deleted fact or unrelated contact must be absent. No profile import, employer submission or external message happens as a side effect of entering a URL, adding facts or changing stages.

## Optional connections

Open Provider accounts from a regular local workspace. For a live smoke test, use a fresh `APPLYDESK_DATA_PATH` and fictional data only; **Try demo** keeps sign-in and drafting off. A fresh board path does not isolate account credentials in macOS Keychain. Each choice identifies the tool, who bills it, what it can access, and the next action. Returning from any of these flows must preserve the role, the packet and the local tracker.

| Scenario | Exercise | Pass condition |
| --- | --- | --- |
| Ask about a role | Open the question composer, enter a question, and inspect the payload with a synthetic account. | No résumé or follow-up data unless pasted into the question, no request before approval, and no change to application status. |
| ChatGPT disconnected | Open Provider accounts, inspect the offer and close it. | No account required. Copy packet works. No packet leaves the Mac. |
| Browser sign-in | Start Sign in with ChatGPT. Cancel in the browser, decline plan access after identifying, or let a pending sign-in expire. | Cancellation, identity-only and timeout have accurate states. None enable plan drafting. Retry opens a new authorization attempt. |
| Plan access | Grant plan usage on an eligible test account. Preview one fictional packet, cancel, then preview and approve it. | The displayed recipient and text match the confirmed request. Only the approved request uses the plan. Local sign-out clears access; the board survives. |
| Expired or unavailable | Use a synthetic expired session, a rejected refresh, an offline connection and an exhausted allowance. | Reconnect or retry is offered as appropriate. Preserve typed edits and allow copying. Returning online does not resend a previous packet. |
| Claude in browser | Select the browser handoff, open Claude, and paste a copied packet yourself. | The URL contains no packet. ApplyDesk never asks for a Claude.ai password or subscription token. |
| Claude Console API | Choose the API explicitly. Cancel setup, test an invalid key, then use an owner-approved test fixture for success. | Describe separate Console billing before entering a key. A rejected key grants no access. Preview identifies Anthropic before sending. Disconnecting Claude preserves ChatGPT and vice versa. |
| Optional Gmail | Skip it; if offered, inspect requested scopes, decline, then disconnect a synthetic connection. | The tracker, packet and follow-up work in every state. A planned integration is labeled unavailable. Enabling Gmail grants only the disclosed scopes. Drafting and sending require distinct user actions. |

Use provider-owned consent for ChatGPT plan access. A Claude browser handoff lets the user paste into their own session. API drafting uses a Claude Console key and Console billing. [OpenAI sign-in and consent](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) · [Anthropic billing](https://support.claude.com/en/articles/9876003-why-is-claude-api-usage-billed-separately-from-my-paid-claude-plan)

## Preview observations for integration

The packaged preview check verifies that an empty workspace stays open when relaunched, a role can be added locally, and an outcome does not change the application stage. Repeat at the minimum window size, with a connected test provider, before a public release.

For a release report, distinguish synthetic tests from real consent, billed provider requests and a clean Finder launch. Record the version, architecture, macOS version, test case and result. Keep records free of résumés, access tokens, real email and account identifiers.
