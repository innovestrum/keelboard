<p align="center">
  <img src="assets/logo.svg" alt="keelboard: agents ask, you decide" width="560">
</p>

AI agents work fast, and often several of them at the same time. When they need a decision from
you, the question gets lost in a long chat. Or the agent doesn't wait, and decides without you.

keelboard is a small board on your own computer. All the questions of your agents wait there, in
one place. You choose an answer, and the agent goes on.

<p align="center">
  <img src="assets/one-place.svg" alt="Without keelboard, two questions get lost in chats, and a third agent gets no answer and decides without you. With keelboard, all three questions wait on one board, you answer each one, and the agents go on." width="800">
</p>

## How it works

1. **The agent asks.** It puts a short question on the board, with options and the one it
   recommends.
2. **You choose.** You see what the question is about, pick an option or write your own answer, and
   send it, or several at once.
3. **The agent goes on.** It gets your answer, writes it down in your project and does the work.

In Claude Code the agent does this by itself. What you only have to decide, you answer on the board.
What you have to do first, such as to sign in somewhere, it asks in the chat, and the board says which
session waits there. [A list beside the chat](docs/agents.md#what-waits-beside-the-chat) shows what waits in all
your projects (in a narrow terminal, after `/board`):

<p align="center">
  <img src="assets/terminal.svg" alt="Answer on the board, here from the terminal. 1. The agent has put an ask on the board and says so in the chat: “Do we keep guest orders?” Below it is the link, at the right a list of the two asks that wait, and above the message box a line that says that this one waits. 2. On the board you choose “Keep them”. 3. The line is gone, one ask waits, and the agent goes on." width="400">
  <img src="assets/desktop.svg" alt="Or do it, and say so in the chat, here in the desktop app. 1. The agent asks in the chat: “👉 Have you signed in to the bank?” 2. On the board the question stands under “Waits in the chat”, with the name of the session, “Payments”, and an arrow: the whole row is the link to it. You press it. 3. In the chat you answer “Yes”. The agent goes on, and the question has left the board." width="400">
</p>

This is the real page: a small garden shop and three invented neighbours, all on one board. Each
project has a coloured mark, and each question shows which project it is from. “All projects” opens the
list, if you want to look at one alone. The page calls a question an **ask**, and you can answer all of them
[without the mouse](docs/run.md#answer-with-the-keyboard). Here are five, one after the other:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark) and (min-width: 601px)" srcset="https://raw.githubusercontent.com/innovestrum/keelboard/HEAD/assets/show-dark.svg">
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/innovestrum/keelboard/HEAD/assets/show-phone-dark.svg">
    <source media="(max-width: 600px)" srcset="https://raw.githubusercontent.com/innovestrum/keelboard/HEAD/assets/show-phone-light.svg">
    <img src="assets/show-light.svg" alt="The board with six asks from four projects, and five of them opened in turn, each with its own way to show what it is about. Place: a map with three places for a second shop, each with its rent and a circle as large as the number of people who pass; the green one is by far the largest. Movement: a gate from above that swings out and hits you, or slides and doesn’t. Time: a month in a calendar with three weeks to close for a new floor; two are red, as the spring fair or Easter falls in them, and the one between them is green. Colour: the front of a music school in green, yellow and light blue, side by side; when it gets dark, only the yellow one can still be seen well. Numbers: a chart of what a shop earns with free delivery from €20 to €70, with its top at €50. Beside each: the options or the value that you set, a field for your own answer, and a button to send." width="800">
  </picture>
</p>

## What an agent can show

To decide well, you have to understand the question first. When words aren't enough, an agent can show
it to you, and so build a bridge:

<p align="center">
  <img src="assets/bridge.svg" alt="Where do we open the second shop? On the left a wall of words: Mill Lane 12, €1,900 rent, 900 people, narrow gate, loud street. The agent shows each of them, as a map, bars, people, a gate that opens and a sound, and these are the stones of a bridge. You walk over it, see the shop and choose." width="800">
</p>

The five questions above are made like that. [Try them yourself](docs/agents.md#examples-to-try): press a
place on the map, open the gate, or let it get dark.

An agent needs some minutes to make such a form, and your project uses it only after your yes. Ready
from the start: a table, a gallery of pictures or sounds, and two pictures side by side.

## Light as a feather

keelboard is one small program, written in Rust. Your computer will hardly notice it.

<p align="center">
  <img src="assets/light.svg" alt="Memory while it runs: Claude Code 67 to 172 MB, keelboard 5 MB, without Docker, with 100 asks. Size of the program: Claude Code 340 MB, keelboard 5 MB. The board starts in 60 ms, in Docker. Your answer, once you send it, gets to the agent in 9 ms, without Docker. A board in use, in Docker, takes less than 0.2% of one processor core. The whole container is 7 MB, packed." width="800">
</p>

<p align="center"><sub><a href="docs/develop.md#how-light-and-fast-it-is">How it was measured</a></sub></p>

## Install

keelboard is a page on your own computer where Claude Code's questions wait for you. It works on a Mac
and on Linux.

The plugin itself is a few small files. **When you open Claude Code after that, it downloads the program:**
one file of 5 to 8 MB, from [keelboard's page on GitHub](https://github.com/innovestrum/keelboard/releases)
into `~/.local/bin`. Then it starts the board. [More about that](docs/agents.md#the-first-start).

**1. Install the plugin,** in a terminal, once for all your projects:

```sh
claude plugin marketplace add innovestrum/keelboard
claude plugin install keelboard@keelboard
```

**2. Open Claude Code** in any project. After your first message or two it says where the board is.

From then on the questions from every project are on the page, and each one says which project it is from.
You can also look at one project alone.

**You want something different in a project?** Type `/keelboard:settings` there. It shows how the board is set
and changes what you ask for: what your agents ask you about, opening the board on your phone too, or
leaving the project out.

You would rather do it yourself? [Install it by hand](docs/run.md#by-hand).

## MCP server

keelboard is also an [MCP](https://modelcontextprotocol.io) server, `keelboard mcp`. It runs on your
computer and gives an agent the tools to put a question on the board and to read your answer. In Claude
Code the plugin sets it up for you. [All the tools, and how to connect another client](docs/agents.md#mcp-server).

Two directories of MCP servers list and rate it:

[![keelboard's score on Glama](https://glama.ai/mcp/servers/innovestrum/keelboard/badges/score.svg)](https://glama.ai/mcp/servers/innovestrum/keelboard)
[![keelboard on the M8ven Trust Index](https://m8ven.ai/badge/mcp/innovestrum-keelboard-njxjzw?v=fd3e5d2f443a07b5aa3082e82d07930a&variant=verified)](https://m8ven.ai/mcp/innovestrum-keelboard-njxjzw?s=readme)

## Good to know

- **It stays on your computer.** keelboard sends nothing to the internet, and only this computer can
  open the board until you [let in another device](docs/run.md#let-other-devices-in), with a key. Your
  agents still talk to their own AI service.
- **Whoever uses this computer can answer for you:** another person at it, or a program. A computer that
  several people share isn't supported yet.
- **It doesn't call you.** There are no notifications yet.
- **Your answer can start an agent.** A Claude Code session that you had closed goes on by itself in the
  background, and uses tokens, even with nobody at the computer. You can
  [turn that off](docs/agents.md#your-answer-wakes-a-closed-session).
- **If a question isn't clear,** one press sends it back, and the agent explains it better.
- **Only Claude Code has been tried so far.** Other agents with a terminal [can use it too](docs/agents.md).
- **It is young.** Things still change.

Once you use it: [start and stop](docs/run.md#by-hand) · [what your agents ask you](docs/agents.md#what-you-are-asked-about) ·
[backups](docs/run.md#back-up-and-restore) · [upgrade](docs/run.md#upgrade) · [remove](docs/run.md#remove)

[Documents](docs/README.md) · [How to work on keelboard](docs/develop.md) · [MIT](LICENSE) © InnoVestrum
