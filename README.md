<p align="center">
  <img src="docs/banner.png" alt="Oats. Meeting notes for Linux people. Unofficial, open source, works with Granola.">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Linux-only-b2c248?style=flat-square&labelColor=292929" alt="Linux only">
  <img src="https://img.shields.io/badge/Rust-Tauri_2-b2c248?style=flat-square&labelColor=292929" alt="Rust and Tauri 2">
  <img src="https://img.shields.io/badge/license-MIT_or_Apache--2.0-b2c248?style=flat-square&labelColor=292929" alt="MIT or Apache-2.0">
  <img src="https://img.shields.io/badge/meeting_bots-0-b2c248?style=flat-square&labelColor=292929" alt="Zero meeting bots">
</p>

<p align="center">
  <b><a href="#get-a-bowl">Get a bowl</a></b> · <a href="#whats-in-the-bowl">Features</a> · <a href="#where-your-words-go">Privacy</a> · <a href="#still-in-the-oven">What's missing</a>
</p>

[Granola](https://www.granola.ai) is a lovely meeting notepad. It doesn't come in Linux flavor. **So we made Oats.**

Sign in with your Granola account, hit **New note**, and go have your meeting. Oats listens, you jot down the bits you care about, and Granola turns it all into notes you'd actually read.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/home-dark.png">
  <img src="docs/home-light.png" alt="The Oats home screen, with upcoming meetings and recent notes">
</picture>

## What's in the bowl

🎙️ **Hears both sides.** Your mic and your computer's audio, through PipeWire. It works with any call app, and no bot ever joins the call.

🧠 **Transcribes on your machine.** Whisper runs locally, so the words show up as people talk.

✍️ **Your scribbles count.** Type half a thought during the call. Granola uses it to shape the summary.

🔎 **Everything's there.** Upcoming meetings, past notes, folders, transcripts, search and chat.

🛟 **Doesn't spill.** Transcripts stay on disk until Granola has them, so a crash or dead Wi-Fi won't eat your meeting.

🌗 **Light and dark.** It follows your desktop.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/transcript-dark.png">
  <img src="docs/transcript-light.png" alt="A transcript, with the other side in grey and you in green">
</picture>

## Get a bowl

Oats is fresh out of the oven, so for now you build it yourself. It takes a few minutes.

You need Rust, Node 20+, CMake, a C++ compiler, libclang, and Tauri's Linux packages. On Debian or Ubuntu:

```sh
sudo apt install build-essential cmake libclang-dev libwebkit2gtk-4.1-dev librsvg2-dev pipewire-bin
npm install
npm run tauri build      # or: npm run tauri dev
```

To add it to your own app menu and dock without installing a package, run `dev/install-local.sh` after a build.

whisper.cpp is compiled for the CPU it's built on. To build a package for other machines, target any CPU with AVX2 instead:

```sh
CMAKE_PROJECT_ggml_INCLUDE=$PWD/dev/portable.cmake npm run tauri build
```

You'll need a Granola account. Reading transcripts and creating notes need a paid Granola plan.

## Where your words go

1. **Audio** stays on your computer. It's turned into text and never saved or uploaded.
2. **The transcript and your notes** go to your Granola account when you press stop.
3. **Granola** writes the summary, and Oats shows it to you.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/enhanced-dark.png">
  <img src="docs/enhanced-light.png" alt="Finished notes for a weekly sync">
</picture>

Oats connects through Granola's documented [MCP server](https://docs.granola.ai/help-center/sharing/integrations/mcp) with a normal browser sign-in (OAuth with PKCE), not its private app API. Your session lives in the desktop keyring, or in a file only you can read if there is no keyring.

**Be cool:** tell people when you're transcribing them. Many places require consent.

## Still in the oven

Oats is young. Compared with Granola's Mac app:

- Speakers are "You" and "Them". There are no names yet.
- A note started from a calendar event takes its title, but isn't linked to the event or its attendees.
- Sharing, templates and editing finished notes open in Granola on the web.
- There is no floating meeting indicator, call detection or automatic stop.

Want one of these? [Open an issue](https://github.com/jpig18/oats/issues), or send a pull request and earn your spoon. 🥄

<details>
<summary><b>For the cooks: tests and data</b></summary>

### Test

```sh
cargo test
npm run tauri build -- --debug --no-bundle
OATS_FAKE_SPEECH=speech.raw OATS_TEST_MODEL=ggml-base.bin dev/e2e.sh /tmp/oats-e2e
```

The last command drives the real app against a mock of Granola on a private X display with fake audio. `speech.raw` is 16 kHz mono signed 16-bit audio.

### Data

| What | Where |
| --- | --- |
| Recordings (text only) | `~/.local/share/oats/recordings`, removed a week after they reach Granola |
| Speech models | `~/.local/share/oats/models` |
| Settings | `~/.config/oats/settings.json` |

</details>

## License

MIT or Apache-2.0, at your option. The bundled fonts, Besley and Hanken Grotesk, are under the SIL Open Font License. Icons are from Lucide (ISC).

Oats is an independent project. It isn't made, endorsed by or affiliated with Granola. The screenshots show made-up meetings.
