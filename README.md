# Mini Teacher

A little black and white pixel room for your Windows desktop. A cat with round glasses works at its desk while you teach, and counts for you:

- **Lines** of code you write in VS Code, on Windows or in WSL.
- **Scribbles**, the pen strokes you write in OneNote, and roughly how much ink that is.

There is nothing to start or choose. Today's numbers are at the top, and the chalkboard has the total. The first time, it also reads what VS Code and OneNote still remember from before.

## Use it
- **Drag** it anywhere. **Click the cat** to pet it.
- **Chalkboard**: your last 14 days or 12 weeks. Point at a bar for its numbers, or open everything in Excel.
- **Pause**: nothing counts until you press play.
- **Minus**: just the cat and its desk, without the card.
- **Menu** (or right-click): colours, size, stay on top, hide when sharing your screen, start with Windows, quit.

The cat types when you code and writes when you do maths. When you stop it thinks, drinks tea, reads, washes, stretches, or dozes, and after a while it walks to the armchair for a nap. It gets dark outside at 7 pm, and in winter it snows.

## What counts
**Lines.** VS Code keeps a copy of each file you save (its "Local History"), and the cat compares those copies. A new non-blank line counts once. Changing it again, re-indenting it, moving it, or undoing a deletion does not count again.
- More than 30 new lines in one save were pasted or written by an AI. They are shown as "Pasted" and not counted. A smaller paste does count.
- The first save of a file that already had code in it counts nothing, because the old lines are not yours to count.
- Code written outside VS Code (IntelliJ, vim, an AI in the terminal) is not seen. If VS Code later saves the same file, those changes come along with that save.
- VS Code keeps at most 50 copies of a file, so the past is incomplete.

**Scribbles.** Every stroke in OneNote has its own time and id, so each counts once, on the day it was written, even if you erase or move it later. This needs the OneNote desktop app to be open. The cat only looks when your pen rests, so the number lags a little. The length of ink is an estimate from the size of the strokes.

The cat only reads. It never changes your code or your notes, and nothing leaves your PC.

## Your data
Everything is in `%APPDATA%\MiniTeacher`: `data.json` (numbers per day), `ink.bin` (which strokes were counted) and `settings.json`. Delete the folder to start again.

## Build it
From WSL or Linux with Rust and mingw-w64:

```sh
rustup target add x86_64-pc-windows-gnu
./build.sh                      # makes MiniTeacher.exe
cargo test                      # the counting rules and the cat's habits
cargo run --example preview     # draws every pose into preview/
cargo run --release --example history -- ~/.vscode-server/data/User/History
```
`MiniTeacher.exe --data <folder>` runs a separate cat with its own data, for trying things out.
