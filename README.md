# Claude Launcher

An unofficial Windows desktop launcher for [Claude Code](https://code.claude.com): pick a project, choose the options and start or resume a session in Windows Terminal. The interface is in Italian. Anthropic does not make or support it.

## Download

Get the latest version from [Releases](../../releases/latest):

- `Claude-Launcher-<version>-setup.exe` is the installer. It needs no admin rights and installs WebView2 if it's missing. The launcher then opens on a page that installs everything else. You only need it once: from 5.3.0 on, the launcher updates itself.

Because the exe isn't signed, Windows may show "Windows protected your PC". Click **More info**, then **Run anyway**.

## Requirements

- Windows 10 or 11, 64-bit.
- An internet connection.
- Claude Code. **Set up this PC** (see below) installs it, or you can run the official installer yourself:
  ```powershell
  irm https://claude.ai/install.ps1 | iex
  ```
  An up-to-date npm, pnpm or yarn install works too. Then sign in from the launcher (**Sign in**) or with `claude auth login`.
- Optional, also installed by **Set up this PC**: Windows Terminal (without it, sessions open in a PowerShell window), Git, Node.js, Python and VS Code.

## Features

- **Set up this PC.** Shows what is installed and what is missing, and installs what you tick, one component at a time: Claude Code, Windows Terminal, Git, Node.js, Python, FreeLLMAPI, OpenPencil with its command line, Phosphor icons and, if you want them, developer tools. Most of them come from winget. It leaves what you already have alone, and one failure doesn't stop the rest. It opens by itself only the first time; later it is in Settings. Windows may ask for permission for some components.
- **Projects.** Each one is a line with its own colour and two-letter code, which its terminal tab keeps too. They come from your Claude Code history and from a projects folder. The projects folder defaults to `%USERPROFILE%\Claude Projects`; change it in Settings. Pin them, or hide them and show them again from Settings.
- **Sessions.** Title, date, model and context size; filter them, search inside the messages and resume them. A warning appears before resuming a long session.
- **Open now.** The sessions running on this PC: which ones are working, which ones are waiting for you and which ones have finished. Click one started from the launcher to bring its window to the front. With the launcher open, Windows notifies you when a session that worked for at least 15 seconds finishes or needs an answer.
- **No double resume.** If a session is already open, the launcher offers its window or a copy of the conversation.
- **Status bar.** Every Claude Code session in the terminal, started from the launcher or by hand, shows model, options, context, 5-hour and weekly limits and cost below Claude. It is a small program inside the launcher, so it needs neither Node.js nor Python. If you already have a status line, the launcher replaces it and remembers it: turn ours off in Settings and yours comes back. In a new folder it appears after you accept Claude Code's trust request, and turning off all hooks turns it off too.
- **Plan limits.** Share of the 5-hour and weekly limits already used and when they reset, read from the data that the status bar saves. Claude Code sends them only with a Pro, Max or Ultra plan.
- **Free models for delegated work.** Optional, off by default: the `fla` command lets Claude hand research, summaries, translations, documents, analysis and code that is not interface work to [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi). Claude keeps interfaces, critical architecture, security and final checks. Each kind of task goes to the provider that suits it, then to the others if that one fails. It needs FreeLLMAPI, Python 3 and Node.js 22.13 or later. Prompts and attached files, code included, go to third-party services. The **Modelli gratuiti** tab in the guide explains how to get a key from seven providers, with their limits and what they do with your data. The launcher only checks whether a key exists and works; it never reads the key.
- **Launch options.** Model, effort, ultracode, speed and permission mode, saved for each project. A project created with **Nuovo progetto** starts with Opus, high effort, ultracode on (run by the free models of `fla` when it is on, by Claude otherwise) and Bypass permissions, so Claude edits files and runs commands without asking: change them on the project page before launching if you prefer. Folders that already existed keep the general settings. Options that your plan, settings or Claude Code version don't offer are hidden and come back on their own; Settings lists them with the reason.
- **PC control.** Optional, off by default, saved for each project: with **Controllo PC** on, Claude can see your screen and use the mouse and keyboard from the terminal session. It is a small MCP server inside the launcher, not Anthropic's computer use, which in the terminal exists only on macOS. Windows asks you for each app in every session, even with Bypass permissions, and nothing is remembered. Browsers and trading apps are view only; terminals, code editors and the Claude app accept only left clicks and scrolling; password managers, the launcher and programs running as administrator are never allowed. Apps you haven't allowed are covered in grey in the screenshots. A banner shows while Claude is using the PC, and **Esc** stops it and removes every permission. These permissions protect the screen, not the shell: a session that can run commands can already do a lot without it.
- **What loads at startup.** CLAUDE.md files, memory, hooks, plugins, skills and MCP servers with an estimated token weight. Anything you turn off is off only in the sessions started from the launcher.
- **Shell below Claude.** Optional: Windows Terminal opens split, with PowerShell, Command Prompt, Git Bash or WSL in the same folder.
- **Several accounts.** Add more Claude accounts (for example personal and school) in Settings and pick one on the project page. Each account is its own Claude Code configuration folder (`CLAUDE_CONFIG_DIR`) with its own sign-in, sessions, settings and plugins.
- **Quick commands.** Start a session with one of your skills or slash commands.
- **Git and next steps.** Branch, changed files, and the open items of `STATE.md` or `NOTE.md`.
- **Automatic updates.** Once a day the launcher asks GitHub for a newer version, checks its signature and installs it the next time you open the app, replacing the old copy. Open Claude sessions keep running. Settings shows the last check and lets you check right away. Updates need an internet connection, and an antivirus can block them because the installer has no Windows certificate. Versions up to 5.2.0 can't update themselves: install 5.3.0 by hand.
- **Help.** A step-by-step guide, plus commands, keyboard shortcuts and CLI flags from the official documentation.

## Data

Settings, the project list, the status bar and `fla` are stored in `%APPDATA%\it.mattia.claude-launcher`. The launcher writes one entry in your Claude Code settings: `statusLine`, in the `settings.json` of each account, after saving a copy in the `backups` folder next to it. Turning the status bar off, removing the account from the launcher or uninstalling puts back what was there. `fla` is connected only to the sessions the launcher starts. More is written only by a setup file that carries a personal configuration, and only if you tick it: it adds the missing files, merges `settings.json` and saves a copy of the old one first. Extra accounts live in `%USERPROFILE%\.claude-<name>`; removing an account from the launcher keeps its folder. The list of open sessions comes from the files Claude Code keeps in `.claude\sessions`, whose format is undocumented: if it changes, the list stays empty. The launcher never reads or stores your credentials: signing in and out goes through `claude auth`. To tell one account's limits from another's it saves a hash of the account ID. PC control sends nothing by itself: screenshots go to Anthropic as part of the conversation, and Claude Code keeps a copy with the session in `%USERPROFILE%\.claude\projects`. The update check is a plain request to GitHub: it sends none of your data and uses no Claude tokens.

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
