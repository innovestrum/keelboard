# keelboard

**Your agents ask, you decide.** keelboard is a small board on your own computer. The questions of all your Claude Code sessions wait there, in one place. You choose an answer, and Claude goes on.

## Install

**1.** Open a terminal and run this line:

```sh
curl -fsSL https://github.com/innovestrum/keelboard/raw/main/install.sh|sh
```

**2.** Open a new session in Claude Code, in the folder of a project. It says where your board is.

That's all. It works on a Mac and on Linux.

### What does this line do?

- **It gets one program,** keelboard, 5 to 8 MB, from our page on GitHub, with a small script that it runs at once.
- **It checks the program.** If it isn't exactly the one that we released, it is refused.
- **It puts it into your home folder,** in `~/.local/bin`, with a text file of licences beside it. It needs no password and changes nothing else. An older one there is replaced: if you have a board already, begin with `/keelboard:settings`.

You can read the scripts first: [`install.sh`](https://github.com/innovestrum/keelboard/blob/main/install.sh), and what it uses, [`get.sh`](https://github.com/innovestrum/keelboard/blob/main/plugin/get.sh) and [`program.txt`](https://github.com/innovestrum/keelboard/blob/main/plugin/program.txt).

Not now? Nothing breaks. Claude asks you in the chat, as before.

## Try it

Write to Claude:

> Plan the new price list. Ask me what is mine to decide.

Claude puts its question on the board, with options and the one that it recommends. You choose, and Claude goes on by itself.

> Show me three ways to lay out the shop's front page, and let me choose on the board.

Now you see the three side by side and press the one that you like.

To change what Claude asks you about, type `/keelboard:settings` and say it in your own words, such as "Ask me about money, not about names."

## Good to know

- **It stays on your computer.** keelboard sends nothing to the internet, your answer goes to Claude as in the chat, and only this computer can open the board, until you let in your phone, with a key.
- **Your answer can start work.** If you have closed a session and then answer its question, it goes on in the background in the permission mode that it had, and uses tokens. The page tells you before. [How to turn that off](https://github.com/innovestrum/keelboard/blob/main/docs/agents.md#your-answer-wakes-a-closed-session)
- **Whoever uses this computer can answer for you,** a program too.
- **It is for Claude Code 2.1.335 or newer.** Nobody has tried it on Windows or in Cowork yet.

## What exactly it does

For those who want to know all of it.

- **Starts:** the board, a page at `127.0.0.1` that stays on when you close Claude Code, and for each session a small helper (an MCP server) that lets Claude ask there.
- **Runs** the program for a moment when a session or a subagent starts, when Claude asks or stops, and when you write. So a question gets to the board, and your answer back. While a question waits, one of these runs stays, for up to 72 hours.
- **Tells Claude** at the start of a session to put on the board what is yours to decide, and what you want to be asked about, in your words. Also which answers are still to be read.
- **Reads:** Claude's questions, your answers to them in the chat, Claude's last message, the end of the file with the conversation, your message in the chat to see that it is from you, and the session's name, folder and how it was started. To go on with a closed session the board asks Claude Code which sessions are open, looks for its conversation in Claude Code's folders and starts `claude` with it. If that gets stuck, it asks whether you are signed in. It ends such a run of a desktop app's session after its turn, or once it needs your permission, so that you can go on in the app. If a run has to begin afresh, it takes the old one out of Claude Code's list, and one that it began by mistake too. The conversation stays.
- **Writes:** by itself only into `~/.keelboard`, where your questions, answers and backups are, and where Claude Code keeps things for the plugin. Nothing into your projects. Files that Claude names for a question or a template it copies to the board. It saves files from there where Claude says, and a page to try a template beside that template.
- **Fetches:** nothing. You install the program yourself, with the line above.
- **Shows:** a list beside the chat of what waits for you, a line above the message box, and at a question in the chat where it is on the board. Until the program is there, it shows how to install that, with the line to copy, and the chat says it once. If you close it, `/board` brings it back.

## Remove it

Remove the plugin where you added it, on claude.ai or with `/plugin` in Claude Code. Then the program, **with all your questions and answers:**

```sh
~/.local/bin/keelboard stop      # and once in the folder of each project that has a board of its own
rm -r ~/.keelboard
rm ~/.local/bin/keelboard*
```

Only switch it off in one project? Run `~/.local/bin/keelboard disconnect` in its folder.

## Help

[How to use it](https://github.com/innovestrum/keelboard/blob/main/docs/run.md) · [Something is wrong](https://github.com/innovestrum/keelboard/issues) · [Report a security hole privately](https://github.com/innovestrum/keelboard/blob/main/SECURITY.md) · [All about keelboard](https://github.com/innovestrum/keelboard)

There is also a plugin from keelboard's own marketplace, which gets the program by itself. You need only one of the two.

[MIT](https://github.com/innovestrum/keelboard/blob/main/LICENSE) © InnoVestrum
