# RoboHelper

A tray application that runs AI actions on the text you have selected, or on a region of
the screen. Windows 11, Ubuntu 22.04 and newer, macOS. Written in Rust.

## What it does

| Do this | And get |
| --- | --- |
| Select text, press **Ctrl+Shift+Alt+Q** | Buttons: shorten, simplify, explain, ask, translate, fix, structure |
| Hold **Ctrl** while selecting text with the mouse | The same buttons |
| Press **Ctrl+Shift+Alt+W** and outline a region | Buttons for pictures: what is it, read the text, translate, ask |
| **Circle something with the mouse pointer**, no button held | The picture buttons for what you circled |

The answer arrives in a window as it is written, rendered as Markdown; it can be copied,
or put in place of the selected text.

Circling: draw a loop, round or square, in one movement and stop. It may stay open by up
to 20 degrees. The circled rectangle is widened by 10 % on every side. It is on by default
and can be switched off in the settings.

Buttons, their prompts and icons are editable. Shortcuts are configurable.

## AI services

LLM7, OpenAI, DeepSeek, Groq, Qwen, Gemini, Claude, LM Studio, and any service that speaks
the OpenAI or the Anthropic protocol, each optionally through a SOCKS or HTTP proxy. The
AI part lives in its own crate, [ai-bridge](https://github.com/mad-app-dev/ai-bridge).

## Building

Rust 1.95 or newer.

```
cargo build --release
```

The binary is `target/release/robohelper`.

## Platform notes

**Windows.** Nothing to set up. Keys of the services are encrypted for your account
(DPAPI).

**Linux, X11.** Keys are kept in the desktop's keyring. The tray icon needs StatusNotifier
support, which Ubuntu ships enabled. The selected text is read from the primary selection,
so no keystroke is sent to the program you are reading in.

**Linux, Wayland.** Wayland does not let a program watch the keyboard and the pointer, so
shortcuts, holding a modifier while selecting, and circling do not work. Instead, bind
these commands to shortcuts in the system settings:

```
robohelper text       # the buttons for the selected text
robohelper region     # choose a region with the desktop's screenshot tool
```

The answer cannot be put back into another program there; copy it.

**macOS.** Allow RoboHelper in *System Settings > Privacy & Security* under *Accessibility*,
*Input Monitoring* and *Screen Recording*, then restart it.

## Files

Settings, buttons, services and the log are in `%LOCALAPPDATA%\RoboHelper` (Windows),
`~/.config/RoboHelper` (Linux) or `~/Library/Application Support/RoboHelper` (macOS).

## Third party

The icons are [Material Design Icons](https://pictogrammers.com/library/mdi/) by
Pictogrammers, under the Pictogrammers Free License
(`crates/robo-helper/assets/MDI-LICENSE.txt`).

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in this work by you, as defined in the Apache-2.0 license, shall be dual
licensed as above, without any additional terms or conditions.
