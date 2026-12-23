# Mini Teacher

A little black and white pixel room for your Windows desktop. A cat with round glasses works at its desk while you teach, and counts for you:

- **Lines** of code you type in VS Code, on Windows or in WSL.
- **Scribbles**, the pen strokes you write in OneNote, and roughly how much ink that is.

It starts from zero the first time you open it, and counts from then on. There is nothing to start or choose. Today's numbers are at the top, and the chalkboard has the total.

It is always there: on top of other windows, and back when Windows starts. Both can be switched off in the menu. Only a game that takes over the whole screen can cover it.

## Use it
- **Drag** it anywhere. **Click the cat** to pet it.
- **Chalkboard**: your last 14 days or 12 weeks. Point at a bar for its numbers, or open everything in Excel.
- **Pause**: nothing counts until you press play.
- **Minus**: just the cat and its desk, without the card.
- **Menu** (or right-click): colours, size, stay on top, hide when sharing your screen, start with Windows, quit.

The cat types when you code and writes when you do maths. When you stop it thinks, drinks tea, reads, washes, stretches, or nods off, and after a while it hops down and leaps onto the armchair for a nap. It gets dark outside at 7 pm, and in winter it snows.

## What counts
**Lines.** VS Code keeps a copy of each file you save (its "Local History"), and the cat compares each new copy with the one before. It looks four times a second, so a line shows up right after VS Code saves it: about a second after you stop typing with autosave on, or at once with Ctrl+S. A new non-blank line counts once. Changing it again, re-indenting it, moving it, or undoing a deletion does not count again. Only what you wrote yourself counts:
- **You have to type it.** The cat counts how many keys you press in VS Code, and new lines need enough of them. It is generous about completion (a third of the letters is enough), but pasted code and code that an AI puts in do not pass. They are shown as "Pasted". It keeps only the number of keys, never which ones, and ignores every other program.
- **Other programs do not count.** If Claude, git or anything else changes the file you have open, the cat sets those lines aside before your next save.
- If one save has both typed and pasted lines, it estimates your share from the keys.
- The first save of a file that VS Code never saved before is judged more strictly, because it may hold old code.
- Code you write in WSL without VS Code (vim, nano) is not seen, and neither is anything saved while the cat is not running.

**Scribbles.** Every stroke in OneNote has its own time and id, so each counts once, on the day it was written, even if you erase or move it later. The first time, the cat goes through your old pages to know which strokes to skip. This needs the OneNote desktop app to be open. The cat only looks once your pen has rested for a second, so the number comes a little later. The length of ink is an estimate from the size of the strokes.

The cat only reads. It never changes your code or your notes, and nothing leaves your PC.

## Your data
Everything is in `%APPDATA%\MiniTeacher`: `data.json` (numbers per day), `ink.bin` (which strokes were counted) and `settings.json`. Delete the folder to start again.

## Build it
From WSL or Linux with Rust and mingw-w64:

```sh
rustup target add x86_64-pc-windows-gnu
./build.sh                      # makes MiniTeacher.exe
cargo test                      # the counting rules, the cat's habits, and that nothing in the room overlaps
cargo run --example preview     # draws every pose into preview/
```
`MiniTeacher.exe --data <folder>` runs a separate cat with its own data, for trying things out.
