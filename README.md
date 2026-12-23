# Oats

An open source meeting notepad for Linux that works with your [Granola](https://www.granola.ai) account. Built with Rust and Tauri 2.

Oats transcribes your calls on your own computer, sends the transcript and your notes to Granola, and shows the notes Granola writes. It's an independent project, not made or endorsed by Granola.

## What it does

- Records the microphone and computer audio through PipeWire. No bot joins the call.
- Turns speech into text locally with Whisper. Audio is never saved or uploaded.
- Creates the note in Granola when you stop, and adds what you typed so the summary reflects it.
- Shows your upcoming meetings, notes, folders and transcripts, with search and chat.
- Keeps recordings on disk until Granola has them, so a crash or lost connection doesn't lose a meeting.

## How it connects

Oats uses Granola's documented [MCP server](https://docs.granola.ai/help-center/sharing/integrations/mcp) with a normal browser sign-in (OAuth with PKCE). It doesn't use Granola's private app API. Reading transcripts and creating notes need a paid Granola plan.

Your session is stored in the desktop keyring, or in a file only you can read if there is no keyring.

## Differences from the Mac app

- Speakers are labelled "You" and "Them". There are no speaker names.
- A note started from a calendar event takes its title, but isn't linked to the event or its attendees.
- Sharing, templates and editing finished notes open in Granola on the web.
- There is no floating meeting indicator, call detection or automatic stop.

## Build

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

## Test

```sh
cargo test
npm run tauri build -- --debug --no-bundle
OATS_FAKE_SPEECH=speech.raw OATS_TEST_MODEL=ggml-base.bin dev/e2e.sh /tmp/oats-e2e
```

The last command drives the real app against a mock of Granola on a private X display with fake audio. `speech.raw` is 16 kHz mono signed 16-bit audio.

## Data

| What | Where |
| --- | --- |
| Recordings (text only) | `~/.local/share/rusty-oats/recordings`, removed a week after they reach Granola |
| Speech models | `~/.local/share/rusty-oats/models` |
| Settings | `~/.config/rusty-oats/settings.json` |

Tell people when you're transcribing them. Many places require consent.

## License

MIT or Apache-2.0, at your option. The bundled fonts, Besley and Hanken Grotesk, are under the SIL Open Font License. Icons are from Lucide (ISC).
