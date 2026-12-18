# MindTray

**A personal mindspace for Windows: capture ideas before they disappear, then make time to return to them.**

MindTray is an in-development Windows application for collecting thoughts, ideas, and visual references in the moment. It is intended for people who often remember seeing something useful or having a promising thought, only to lose it before they can write it down or explore it.

Saving ideas is only the first step. MindTray aims to help bring them back to your attention, give you ways to explore their context and potential, and leave the decisions and actions in your hands.

## The idea

MindTray is being designed around a lightweight capture-to-reflection loop:

1. **Capture** a thought, idea, screenshot, photo, or other reference with as little interruption as possible.
2. **Organize** captured material so it can be found and revisited.
3. **Return to it** through considerate reminders, rather than letting it disappear into an ever-growing archive.
4. **Explore it** with optional research agents that can investigate related work, connections, context, and potential value.
5. **Decide for yourself** what to do. Agents are intended to research and inform, not carry out ideas on your behalf.

The project is expected to grow as it is developed. This is the current direction, not a promise that every capability is already available.

## How MindTray is envisioned

MindTray is planned as a set of connected experiences:

- **Windows tray app:** Keep MindTray available in the background and quickly capture a thought from the system tray.
- **Screen and image capture:** Use a shortcut to capture a screen snip, add an optional note, and keep the image with the thought. Support for other sources, such as photos, may follow.
- **Main Windows app:** Review and organize thoughts, and work through them in a focused, conversation-like view.
- **Local web interface:** Configure the application in more depth through a web experience hosted locally on the user's machine.
- **Reminders:** Bring selected ideas back to the user's attention on a daily basis, with the timing and behavior refined as the project develops.
- **Optional research agents:** Assign an idea for research into its context, relationships, feasibility, or potential worth. The user stays in control of decisions and execution.

## Current development status

MindTray is under active development and is **not yet a complete or production-ready application**. The first prototype is currently targeted for approximately one month from now; this is a development goal and may change.

### Implemented prototype pieces

- A Windows desktop application built with WinUI 3.
- A system-tray experience with quick text capture.
- A global screen-capture shortcut (`Ctrl+Alt+Shift+S`) that opens the Windows snipping experience.
- A folder picker for captured images that remembers the selected folder, plus an optional note popup.
- A main-window thought list and a conversation-style reflection view.
- A Rust SQLite package containing a database gateway, schema, and database setup/reset utility.

### Not implemented yet

- Daily idea reminders.
- Research agents or automated idea evaluation.
- The locally hosted web configuration interface.
- End-to-end database integration with the Windows application.
- Durable storage for all thoughts and reflection conversations.

At present, quick text captures are stored locally as JSON. Screen images are saved to the selected folder, but their thought entries and the main-window thought/reflection state are currently session-only. The reflection prompts are scripted examples, not AI-generated research or image understanding.

## Technology

- **Desktop:** C#, .NET 10, WinUI 3, and Windows App SDK.
- **Database package:** Rust and SQLite via `rusqlite`.
- **Platform:** Windows.

## Repository layout

```text
src/
├── MindTray.Desktop/    WinUI desktop and system-tray application
└── MindTray.DataBase/   Rust SQLite gateway, schema, and database utility
```

Other product areas, including the planned web experience and agent functionality, are not implemented yet.

## Build and test

Install the .NET 10 SDK and a Rust toolchain, then run these commands from the repository root:

```powershell
dotnet build src\MindTray.Desktop\MindTray.Desktop.csproj
cargo test --manifest-path src\MindTray.DataBase\Cargo.toml
```

The desktop application requires Windows. The Rust database package and its tests can be built with Cargo on supported development platforms.

## Project direction

MindTray is intended to help turn fleeting thoughts into things you can revisit and understand—not to pressure you into acting on every idea, or to hand control of your ideas to an agent. The aim is to make capture easy, reflection useful, and follow-through more deliberate.
