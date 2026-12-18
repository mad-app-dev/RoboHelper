# Migration from the Java application (AI Helper)

The Java program is the specification of behaviour; its code was not translated line by
line.

## Module map

| Java | Rust |
| --- | --- |
| `ai/*`, `SecretStore` (protocols), `ProxyType`, `ReasoningLevel` | crate `ai-bridge` |
| `ai/PromptTemplate`, `buttons/*` | `robo-core/buttons` |
| `ai/ImageEncoder`, the arithmetic of `gui/RegionSelector` | `robo-core/region` |
| `Hotkey`, `input/HotkeyManager`, `input/KeyboardState` | `robo-core/{hotkey,keys,input}` |
| `input/MouseGestureManager` | `robo-core/gesture` |
| (new) circling with the pointer | `robo-core/lasso` |
| `Settings`, `ConfigTransfer`, `I18n`, `AppPaths` | `robo-core/{settings,config,i18n,storage}` |
| `Main` | `robo-helper/app` |
| `gui/*` | `robo-helper/{ui,theme,tray,host}` |
| `input/{ClipboardCapture,ForegroundWindow,MenuKeyGuard}`, `Autostart`, `SecretStore` | `robo-helper/{worker,platform}` |
| `Log` | `robo-helper/logging` |

Order of work: ai-bridge, robo-core, application, Windows, Linux, macOS.

## Deliberate differences

- Name, data directory and autostart entry are RoboHelper's; nothing is migrated from AI
  Helper. Its exported configuration can be imported. Keys exported on Windows are
  readable on Windows by the same account only, as before.
- New: circling a region with the pointer, and its setting `lassoEnabled` (on by default).
- New services: LM Studio, OpenAI compatible, Anthropic compatible.
- Claude is spoken to in Anthropic's own Messages API rather than its OpenAI compatible
  one, so the reasoning level of a button now takes effect.
- The tray menu and the file and message dialogs are the system's own.
- Only one instance runs at a time.
- "Start with Windows" is now "Start with the system".
- Text that equals what is already on the clipboard is now recognised as selected. The
  Java program compared the two texts and reported that nothing was selected.
- Linux reads the primary selection instead of sending Ctrl+C.
- The windows are drawn by the program itself after the look of the Java ones, with the
  same theme colours and the fonts of the system.
- The settings window is in two columns, so that it fits on a low screen.

## Ambiguities, and how they were settled

- "Add 10 % around the circled area": 10 % of its width and height on each side.
- "The area may be open by 20 degrees": the pointer has to turn at least 340 degrees
  around the middle of what it drew, and end near where the loop began.
- A round area becomes its bounding rectangle, not necessarily a square: a wide ellipse
  gives a wide picture.
- A loop is looked for after the pointer pauses for a quarter of a second; it has to be
  drawn within three seconds and be at least 60 by 30 pixels. Full screen games are
  ignored (Windows).

## Kept as in the Java program

- Reading a selection and putting an answer back go through the clipboard, and only text or
  a picture that was there is restored; a copied list of files, for one, is lost.

## Not verified

- macOS: never run, and not yet built on a Mac. The code passes clippy for the macOS target
  with TLS left out; CI has a macOS job, which GitHub had not run when this was written.
- Linux: run on Ubuntu 22.04 with a virtual X server and the Openbox window manager, not on
  a GNOME or KDE desktop.
- Wayland: not run.
- Claude's real service: no key was available; the protocol was checked against LM Studio's
  Anthropic compatible endpoint.
