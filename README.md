# Claude Launcher

An unofficial Windows desktop launcher for [Claude Code](https://code.claude.com): pick a project, choose the options and start or resume a session in Windows Terminal. The interface is in Italian. Anthropic does not make or support it.

## Download

Get the latest version from [Releases](../../releases/latest):

- `Claude-Launcher-<version>-setup.exe` is the installer. It needs no admin rights and installs WebView2 if it's missing. You only need it once: from 5.3.0 on, the launcher updates itself.

Because the exe isn't signed, Windows may show "Windows protected your PC". Click **More info**, then **Run anyway**.

## Requirements

- Windows 10 or 11, 64-bit.
- Claude Code. If it is missing, the launcher shows an **Install Claude Code** button that runs the official installer in a PowerShell window:
  ```powershell
  irm https://claude.ai/install.ps1 | iex
  ```
  If you installed it with npm, run `claude install` once. Then sign in from the launcher (**Sign in**) or with `claude auth login`.
- Optional: Windows Terminal (without it, sessions open in a PowerShell window), Git and VS Code.

## Features

- **Projects.** Each one is a line with its own colour and two-letter code, which its terminal tab keeps too. They come from your Claude Code history and from a projects folder. The projects folder defaults to `%USERPROFILE%\Claude Projects`; change it in Settings. Pin them, or hide them and show them again from Settings.
- **Sessions.** Title, date, model and context size; filter them, search inside the messages and resume them. A warning appears before resuming a long session.
- **Open now.** The sessions running on this PC: which ones are working, which ones are waiting for you and which ones have finished. Click one started from the launcher to bring its window to the front. With the launcher open, Windows notifies you when a session that worked for at least 15 seconds finishes or needs an answer.
- **No double resume.** If a session is already open, the launcher offers its window or a copy of the conversation.
- **Status bar.** Every session started from the launcher shows model, options, context, 5-hour and weekly limits and cost below Claude. It is a small program inside the launcher, so it needs neither Node.js nor Python. If you already have a status line, yours stays. In a new folder it appears after you accept Claude Code's trust request, and turning off all hooks turns it off too.
- **Plan limits.** Share of the 5-hour and weekly limits already used and when they reset, read from the data that the status bar saves. Claude Code sends them only with a Pro, Max or Ultra plan.
- **Free models for easy tasks.** Optional, off by default: the `fla` command lets Claude hand easy tasks to [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi). It needs FreeLLMAPI, Python 3 and Node.js 22.13 or later. Prompts and attached files go to third-party services.
- **Launch options.** Model, effort, ultracode, speed and permission mode, saved for each project. Options that your plan, settings or Claude Code version don't offer are hidden and come back on their own; Settings lists them with the reason.
- **What loads at startup.** CLAUDE.md files, memory, hooks, plugins, skills and MCP servers with an estimated token weight. Anything you turn off is off only in the sessions started from the launcher.
- **Shell below Claude.** Optional: Windows Terminal opens split, with PowerShell, Command Prompt, Git Bash or WSL in the same folder.
- **Several accounts.** Add more Claude accounts (for example personal and school) in Settings and pick one on the project page. Each account is its own Claude Code configuration folder (`CLAUDE_CONFIG_DIR`) with its own sign-in, sessions, settings and plugins.
- **Quick commands.** Start a session with one of your skills or slash commands.
- **Git and next steps.** Branch, changed files, and the open items of `STATE.md` or `NOTE.md`.
- **Automatic updates.** Once a day the launcher asks GitHub for a newer version, checks its signature and installs it the next time you open the app, replacing the old copy. Open Claude sessions keep running. Settings shows the last check and lets you check right away. Updates need an internet connection, and an antivirus can block them because the installer has no Windows certificate. Versions up to 5.2.0 can't update themselves: install 5.3.0 by hand.
- **Help.** A step-by-step guide, plus commands, keyboard shortcuts and CLI flags from the official documentation.

## Data

Settings, the project list, the status bar and `fla` are stored in `%APPDATA%\it.mattia.claude-launcher`. The launcher connects them only to the sessions it starts and doesn't change your Claude Code settings. Extra accounts live in `%USERPROFILE%\.claude-<name>`; removing an account from the launcher keeps its folder. The list of open sessions comes from the files Claude Code keeps in `.claude\sessions`, whose format is undocumented: if it changes, the list stays empty. The launcher never reads or stores your credentials: signing in and out goes through `claude auth`. The update check is a plain request to GitHub: it sends none of your data and uses no Claude tokens.

## Build from source

You need Node.js 20.19 or later in the 20 series, or 22.12 or later, Rust (stable, MSVC toolchain) and Visual Studio Build Tools with C++ and the Windows SDK.

```powershell
cd app
npm ci
node scripts/pacchetto.mjs
```

The script runs `npx tauri build` and keeps your local paths out of the exe. It puts the exe in `app/src-tauri/target/release/` and the installer in `app/src-tauri/target/release/bundle/nsis/`. It also downloads the Claude Code documentation pages that the Help page uses (`app/scripts/fetch-docs.mjs`); they aren't stored in this repository.

## License

MIT. The interface uses the [Archivo](https://github.com/Omnibus-Type/Archivo) font, under the SIL Open Font License (`app/src/fonts/OFL.txt`). Licenses of everything inside the exe are in `app/src-tauri/THIRD-PARTY.txt`, which the installer copies next to the app; `node scripts/licenze.mjs` regenerates it. "Claude" is a trademark of Anthropic; this project is not affiliated with Anthropic.
