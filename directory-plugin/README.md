# keelboard

AI agents work fast, and often several of them at the same time. When they need a decision from you, the question gets lost in a long chat.

keelboard is a small board on your own computer. The questions that Claude Code has for you wait there, from all your projects, in one place. You choose an answer, and Claude goes on.

It is for Claude Code on a Mac or on Linux, 2.1.335 or newer. Nobody has tried it on Windows or in Cowork yet, and in a chat on claude.ai it can do nothing.

## Install the program

The plugin is a few small text files, and **it downloads nothing**. The board itself is a program of 5 to 8 MB, and you install it yourself, with one line in a terminal:

```sh
curl -fsSL https://github.com/innovestrum/keelboard/raw/main/install.sh|sh
```

The line runs a small script at once and doesn't show it to you. If you want to read first what it does: [`install.sh`](https://github.com/innovestrum/keelboard/blob/main/install.sh) fetches two more files, [`get.sh`](https://github.com/innovestrum/keelboard/blob/main/plugin/get.sh) and [`program.txt`](https://github.com/innovestrum/keelboard/blob/main/plugin/program.txt), and starts the first. `program.txt` names one version and its checksums. `get.sh` gets that version from [keelboard's releases](https://github.com/innovestrum/keelboard/releases), refuses any file with another checksum, and puts the program into `~/.local/bin`, with the licences of what is in it beside it. It needs no administrator. Where there is no ready-made program, it says how to build one.

Then open a new session of Claude Code. The board starts, and a line says where it is, mostly at http://127.0.0.1:8080.

**Without the program** the plugin has no board, and all questions stay in the chat. It says once in the chat that the program is missing, with the line above. A pane beside the chat shows the same in each session until you close it. Then it stays closed, and `/board` brings it back.

## Three examples

**1. A decision waits for you.** You write to Claude:

> Plan the new price list. Ask me what is mine to decide.

Claude puts a question on the board, such as "From what order on is delivery free?", with options and the one that it recommends. The chat has the link. You choose and send, and Claude goes on by itself.

**2. A question that is easier to see.** You write:

> Show me three ways to lay out the shop's front page, and let me choose on the board.

Claude shows the three side by side on the board. You press the one that you like, and can add a note.

**3. Change what you are asked about.** You type `/keelboard:settings`, and then:

> Ask me about money and about what customers see. Not about names or tests.

Claude puts your words on the board. After your yes there, each new session in this project gets them.

## What it does on your computer

**It runs** the program `keelboard` through [hooks](https://code.claude.com/docs/en/hooks), small commands that Claude Code calls by itself:

- When a session opens: it starts the board, if that doesn't run yet, and tells Claude what you want to be asked about in this project.
- When Claude opens a dialog with a question: the question is on the board too. The first answer counts.
- When Claude stops: if its message ends with a question, the board says that this session waits for you. If something on the board waits for your answer, a hook waits too, for up to 72 hours, and wakes Claude with it.
- When you write in the chat: it takes the line about this session off the board.

**It starts** two things. One is the board, a server for this computer only, at 127.0.0.1. It stays when you close Claude Code. The other is an MCP server for each session. It gives Claude the tools to ask on the board, and tells it to put there what you only have to decide.

**It shows** a list beside the chat of what waits for you, or, without the program, how to install that. There you can copy the line above with a press, which does nothing else. Claude doesn't get to see either.

**It reads** what Claude Code hands to its hooks: Claude's questions, its last message, your message in the chat to see that it is from you, the session's id, name and folder, and how its Claude Code was started. When Claude stops, it also reads the end of the file in which Claude Code keeps the conversation.

**It writes** by itself only into `~/.keelboard`, where the board, its log and its backups are, and into the plugin's own folder of Claude Code. It writes nothing into your projects.

**It sends** nothing to the internet, and it fetches nothing. What you answer goes to Claude, as if you had written it in the chat.

**Whoever uses this computer can answer for you,** also a program. A board on your phone is possible, with a key, and only if you set it up.

## Your answer can start work without you

If you have closed a session of Claude Code and then answer its question on the board, **the session goes on by itself in the background, and uses tokens,** with nobody at the computer. For that the board asks Claude Code which sessions are open, looks through its folders of conversations for the file of this one, and starts `claude` with it. It has the permission mode that it had before. The page tells you before you answer.

To turn that off for all projects:

```sh
~/.local/bin/keelboard board KEELBOARD_WAKE=off
```

[More about that](https://github.com/innovestrum/keelboard/blob/main/docs/agents.md#your-answer-wakes-a-closed-session)

## Turn it off, or remove it

- **For one project:** `~/.local/bin/keelboard disconnect` in its folder.
- **The list beside the chat:** `~/.local/bin/keelboard board KEELBOARD_PANE=off`.
- **All of it:** remove the plugin where you have added it, on claude.ai or with `/plugin` in Claude Code. The board and the program are still there then. To remove them with **all your questions and answers**:

```sh
~/.local/bin/keelboard stop      # and once in the folder of each project that has a board of its own
rm -r ~/.keelboard
rm ~/.local/bin/keelboard ~/.local/bin/keelboard-LICENSES.txt
rm -f ~/.local/bin/keelboard.before      # after an upgrade
```

## If you have keelboard's other plugin

There is one that gets the program by itself, from keelboard's own marketplace. The two are the same otherwise, and have the same name. You need only one. If you have both, Claude Code runs only one of them, so no question comes twice. If you have added this one on claude.ai, it is the other one that runs, else the one that Claude Code loads first.

## Help

- [All about keelboard](https://github.com/innovestrum/keelboard), and [how to use it](https://github.com/innovestrum/keelboard/blob/main/docs/run.md)
- Something is wrong: type `/keelboard:settings`, or [tell us](https://github.com/innovestrum/keelboard/issues)
- Privacy: all that keelboard has of yours is in `~/.keelboard` on your computer, and we get none of it
- A security hole: [please report it privately](https://github.com/innovestrum/keelboard/blob/main/SECURITY.md)

[MIT](https://github.com/innovestrum/keelboard/blob/main/LICENSE) © InnoVestrum
