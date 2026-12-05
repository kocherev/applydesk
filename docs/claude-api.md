# Connect the Claude API

This optional provider uses your own Anthropic developer API key. It is not a
Claude.ai sign-in and does not draw from a Claude subscription. Use the board
and packet editor without connecting any provider.

1. Open [Claude Console's API keys page](https://platform.claude.com/settings/keys).
2. Follow the [developer key guide](https://platform.claude.com/docs/en/manage-claude/api-keys)
   to make a key scoped to one workspace. Organization-wide keys that require
   a workspace header are not supported in this version. Check that the
   workspace has API credits and a spend limit you are comfortable with.
3. In ApplyDesk, choose Claude API and enter the key in the secure input. A
   read-only models request checks the key. ApplyDesk uses the first available
   active Haiku model, or Sonnet when Haiku is unavailable. ApplyDesk does not
   quietly switch to Opus. The selected model is shown in the connection.
4. To generate a draft, preview the full packet, then confirm sending it to
   Anthropic. Treat the draft as unverified and review every field yourself.
   Inference is billed by Anthropic to the owner of the key. ApplyDesk does not
   send to an employer, start background requests, or operate Claude tools.
5. Disconnect in ApplyDesk to remove the local connection. Disable or delete
   the key in Console if you want to revoke it at the provider.

The key and selected model are stored in macOS Keychain, separate from the job
board and ChatGPT. The API client uses the [official Claude Platform
API](https://platform.claude.com/docs/en/api/overview) and sends the key only to
the fixed Anthropic HTTPS endpoint, with redirects disabled. Do not paste keys
into a job note, prompt or support request.

Anthropic's [authentication guidance](https://code.claude.com/docs/en/legal-and-compliance#authentication-and-credential-use)
does not allow third-party apps to collect Claude.ai logins or use consumer
plan tokens on their users' behalf. This app does not accept Claude Code
setup tokens or read credentials from existing Anthropic apps. No Anthropic
SDK or artwork is vendored.

## Use your subscription manually

Copy a packet from ApplyDesk and paste it yourself in Claude’s own interface if you prefer to use your existing subscription. The app does not place the packet in a URL or send it on your behalf. Anthropic also allows platforms to run its unmodified Claude Code binary in certain cases under its Commercial Terms. ApplyDesk does not bundle or invoke Claude Code, and does not collect setup tokens.

### Browser-based organization linking

Anthropic documents [linked Console billing](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing), a beta browser authorization. It requires a registered app and a backend operator service account. Subscribers without direct Claude API billing cannot link through that flow. This local preview doesn't include a hosted service or use linked billing.
