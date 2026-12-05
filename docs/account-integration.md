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
