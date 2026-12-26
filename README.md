# TypeWell

A writing coach that works in any app. TypeWell is desktop software that the user installs on their computer (not a web app or browser extension). It runs in the background from the system tray. Press a hotkey on a message and get a better version instantly, with a short explanation of what was wrong. TypeWell saves only the messages you chose to check and uses them to show how your grammar and sentence structure improve over time.

## Problem

- People who want to write better rarely open a separate app to practise grammar.
- Existing grammar tools either **fix text without teaching** (hotkey rewriters) or **watch everything you type** (always-on checkers), which raises privacy concerns.
- Nobody shows you clearly whether your writing is actually improving over months.

## How it works

1. **The user sets their own hotkey** during setup.
2. While writing a message in any desktop app (chat, email, an AI prompt, a browser tab), the user selects the text and presses the hotkey.
3. TypeWell reads **only the selected text**. Nothing is captured without the user pressing the key.
4. A popup window appears next to the cursor and shows an **improved version on the spot**:
   - differences highlighted against the original
   - **Fixes** (real errors) shown separately from **Polish** (clearer or stronger phrasing)
   - a one-line reason for the top 1–2 changes
   - buttons: **Replace / Copy / Dismiss**
   - the user's tone and voice kept (a casual message stays casual)
5. In the background, the approved message is saved and its mistakes are categorised for progress stats.

The instant improvement gives the user a reason to keep using the tool. A tool that stays silent gets forgotten.

## Core principles

- **Consent first:** only text the user explicitly sends to TypeWell with the hotkey is read.
- **Teach, don't just fix:** every correction is a small lesson, so the user eventually needs the tool less.
- **Fast:** the improved version appears in under 2 seconds (streamed). Deeper analysis runs afterwards in the background.
- **Private by default:** data is stored locally, cloud sync is opt-in, and the user can delete any entry or everything.

## Progress tracking

Built only from messages the user approved:

- **Errors per 100 words**, by category: articles, tenses, prepositions, subject–verb agreement, word order, run-on sentences, punctuation, spelling.
- **Sentence structure trends:** average sentence length, run-on rate, main point first or buried, vocabulary variety.
- **Edit distance over time:** how much TypeWell had to change. A falling number is the clearest sign of improvement.
- **Top recurring patterns**, with the user's own sentences shown before and after.
- **Weekly digest:** top 3 patterns, rewrites, and short practice exercises on the weakest areas.

Notes on measurement:
- Normalise by word count, not raw error counts.
- Users press the hotkey mostly on messages they're unsure about (selection bias), so compare week with week rather than presenting absolute error rates.
- Count typos (fast-finger errors) separately from grammar mistakes.

## Retention

Because the tool only acts when the hotkey is pressed, users may forget it exists. Light reminders help:
- a system tray icon that shows the hotkey on hover and opens the stats window
- start TypeWell automatically when the user logs in
- a weekly digest as a desktop notification ("You improved 12 messages this week")
- lightweight streaks or milestones

## Privacy

- Approved messages are stored to build stats, and the user is told this clearly.
- Local storage by default, with an optional retention limit (for example full text for 90 days, then only mistake metadata).
- Obvious secrets (API keys, card numbers, OTPs) are detected and skipped locally, even in approved text.
- One-click delete for a single entry or all data.

## Technical approach

TypeWell is a native desktop application with an installer for each platform. It does not need a browser.

| Layer | Approach |
|---|---|
| **App shell** | Cross-platform desktop framework, for example **Tauri** (Rust core with a web-based UI, small installers) or Electron. Runs in the background with a system tray icon and starts at login. |
| **Global hotkey** | Registered with the operating system, so it works in every app. The user sets the key during setup. On **Wayland**, use the desktop portal's GlobalShortcuts interface. |
| **Text capture** | Read the selected text: simulate copy and read the clipboard (restore the old clipboard contents afterwards), or read the primary selection on Linux. Accessibility APIs (UI Automation on Windows, AX on macOS, AT-SPI on Linux) are a later improvement. |
| **Write back** | **Replace** pastes the improved text over the selection. **Copy** puts it on the clipboard, which is the reliable fallback where pasting is blocked (for example some Wayland setups). |
| **Popup** | Always-on-top overlay window near the cursor. Streams the improved version. |
| **Instant rewrite** | Fast LLM call, streamed. Returns the corrected text, Fixes and Polish, and the top reasons. The API key is kept in the OS keychain. |
| **Background analysis** | A second pass categorises mistakes and computes structure metrics. |
| **Storage** | Local SQLite database in the user's app data folder: message, corrected version, mistake categories, timestamps. |
| **Stats UI** | A window opened from the tray: trends over time, plus the weekly digest. |
| **Packaging** | Linux: AppImage, .deb, Flatpak. Windows: .msi or .exe installer. macOS: signed and notarised .dmg (needs Accessibility permission for the hotkey and paste). Built-in auto-update. |
| **Later** | Local or small model option for offline and private use, a mobile keyboard. |

## MVP scope

1. Installable desktop app (Linux first, then Windows and macOS) with a tray icon, start at login, and a user-set global hotkey.
2. Streamed improved version in a popup: highlighted differences, Fixes versus Polish, 1–2 reasons, Replace / Copy / Dismiss.
3. Background categorisation and local storage of approved messages.
4. Stats window: errors per 100 words by category over time, structure trends, edit distance trend.
5. Weekly digest as a desktop notification.

## Current state (v0.1, Linux)

Built so far:

- Tray app that keeps running in the background (Improve selected text, Settings, Quit).
- Settings window: Gemini API key (stored in the system keyring), hotkey, model, and one-click delete of all saved messages.
- Hotkey: on GNOME, TypeWell registers a custom keyboard shortcut that runs `typewell --trigger`. GNOME 46 has no GlobalShortcuts portal, so the portal route is for later. On other desktops, bind that command by hand.
- Popup: streamed improved version, highlighted differences, Fixes and Polish with reasons, Replace / Copy / Dismiss.
- More variants: a button in the popup asks for three other ways to write the message (shorter, more formal, friendlier). Each type has its own button for more variants of that type. Click one and Replace or Copy use it.
- Replace: on X11 with `xdotool` it pastes over the selection. On Wayland it copies the text and asks the user to press Ctrl+V.
- Local check for secrets (API keys, tokens, private keys, card numbers). Matching text is not sent or saved.
- Each checked message is saved in SQLite with its changes, word count and edit distance, ready for the stats window.

- Start at login, through an entry in `~/.config/autostart/`. It is on by default and can be turned off in settings.

Not built yet: stats window, weekly digest, installers for Windows and macOS.

## Development

Needs Rust, Node with pnpm, and the Tauri system packages for Linux (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`, `libssl-dev`, `build-essential`) plus `wl-clipboard` (Wayland) or `xclip` (X11).

```bash
pnpm install
pnpm dev            # run the app
pnpm build          # build the .deb and AppImage installers
cd src-tauri && cargo test
```

- `src-tauri/src/` holds the Rust core: `lib.rs` (app, tray, commands), `capture.rs` (selection and clipboard), `gemini.rs` (streamed rewrite), `db.rs` (storage), `hotkey.rs` (GNOME shortcut), `secrets.rs` (secret detection), `config.rs` (settings).
- `ui/` holds the popup and settings windows as plain HTML, CSS and JavaScript, with no build step.
- Data is stored in `~/.local/share/app.typewell.desktop/`.

## Competitive landscape

| Feature | Hotkey rewriters (Writing Tools, ReWrite, Scraib, WunderType, Rephrase, Kalamy) | Grammarly | GrammarTrack | **TypeWell** |
|---|---|---|---|---|
| Works in any app via hotkey | ✅ | ✗ (always on) | ✗ | ✅ |
| Only the text the user approves | ✅ | ✗ | ✅ | ✅ |
| Explains why it changed something | Rarely | Partly | ✅ | ✅ |
| Tracks progress over time | ✗ | ✅ (basic weekly email) | ✅ | ✅ |
| Tracks sentence structure, not just errors | ✗ | ✗ | ✗ | ✅ |
| Installable desktop app | Most | ✅ | ✗ | ✅ |
| Linux / Wayland support | Rare | Limited | ✗ | ✅ (first platform) |

**Differentiation:** the hotkey rewrite alone is not unique. What makes TypeWell different is the **learning layer**: explanations, recurring patterns, sentence-structure trends, and showing that the tool changes less of the user's writing over time. All of it is privacy-first and built only from messages the user approved.

**Risks:**
- The gap is real but narrow. Grammarly or an open-source rewriter could add a similar learning layer.
- Users may forget to press the hotkey.
- LLMs sometimes "correct" text that was already fine, so explanations need to be accurate.

**Shortcut:** Writing Tools is an open-source desktop app. Forking it could provide the global hotkey, text capture and popup basics, leaving effort for the learning and stats layer. Check its license first.

## Open questions

- Who is the first target user: non-native English professionals, students, or developers writing prompts and messages?
- Business model: free and open source, or freemium (free rewrites, paid stats and digest)?
- Should there be a "learning mode" where the user retypes the fix instead of clicking Replace?
- Support other languages beyond English?
- Which platforms ship after Linux, and in what order: Windows or macOS?
- Use a cloud LLM API key supplied by the user, a TypeWell-hosted backend, or both?
