# ChatGPT account integration

The tracker and application handoff should remain usable without an account.
An optional ChatGPT connection is for AI assistance with an individual packet.
It is not the account for the local workspace or an importer for chat history.

OpenAI documents an [open-source sign-in path](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)
that can use an eligible ChatGPT plan without an API key. Identity and plan
usage are separate permissions. The user chooses their account in the system
browser, grants or declines permission for plan usage, and can disconnect later.
The app should let the user review the packet before any network request includes
it. Never send contacts or a résumé automatically; no automatic filing,
follow-up messages, analytics, or background AI requests.

The OAuth boundary needs PKCE, nonce and state checks, a loopback listener,
verified identity, and credentials outside the project and workspace file.
The [OpenAI DevKit](https://github.com/openai/sign-in-with-chatgpt-devkit)
is a useful reference, but its published license is noncommercial. Do not
relicense it as MIT or copy it into the app.

## Start without an account

Open the local board or try the fictional example first. When you want help
drafting or reviewing a role, connect ChatGPT from the account controls.
OpenAI opens in your default browser and asks which account and workspace
to use. A workspace connection and permission to use its plan are separate:
if sign-in succeeds but plan usage is off, enable it from the account controls
or copy the reviewed prompt to your browser. ApplyDesk currently tracks one
active ChatGPT registration on a device; it is not a multi-account picker.

This path can use an eligible Plus or Pro plan in a local open-source app.
It is not a promise that every user, workspace or region is eligible, and
there is no automatic fallback to separately billed OpenAI API requests.
See [OpenAI's OSS example](https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt)
and [Manage ChatGPT usage](https://chatgpt.com/settings/usage).
Claude is optional and uses a separate, billed Claude Console API key, not a
Claude subscription cookie, Claude Code setup token or consumer session.

## Check a connection with fictional data

1. Use an eligible account you control and select ApplyDesk's ChatGPT sign-in.
2. Approve plan usage on OpenAI's page and return to verify that the app
   shows your connected account and plan permission.
3. On a fictional job and applicant profile, review and approve one tiny
   fit or drafting request. Successful sign-in alone does not prove inference:
   wait for a complete response in the app.
4. If permission is off, opt in or use the copy-only fallback. If the plan hits
   a request limit, open the usage page. To stop using the account in ApplyDesk,
   disconnect it; check ChatGPT settings if remote revocation isn't confirmed.

The test suite uses synthetic tokens and stream fixtures. It does not exercise
a real OpenAI account, incur model usage, or claim live plan sharing is verified.
