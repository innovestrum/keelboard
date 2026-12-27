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

In Claude Code, what the agent asks in the chat is on the board too. Answer where you like, once is
enough: from the board your answer goes to the chat, and what you write in the chat takes the question
off the board. [A list beside the chat](docs/agents.md#what-waits-beside-the-chat) shows what waits in all
your projects (in a narrow terminal, after `/board`):

<p align="center">
  <img src="assets/terminal.svg" alt="Answer on the board, here from the terminal. 1. The agent asks in the chat: “Do we keep guest orders?” Below it is a link to the board, at the right a list of the two asks that wait, and above the message box a line that says that this one waits. 2. On the board you write “Keep them”. 3. The line is gone, one ask waits, and the agent goes on." width="400">
  <img src="assets/desktop.svg" alt="Or answer in the chat, here in the desktop app. 1. The same question, with the link, the list and the line, and the app’s buttons “Keep them” and “Remove them”. 2. You press “Keep them” in the chat. The agent goes on, the line is gone, and one ask waits. 3. On the board the question is struck out, and the other one still waits." width="400">
</p>

This is the real page: a small garden shop and three invented neighbours, all on one board. Each
project has a coloured mark, and each question shows which project it is from, and which of its
agents asks if there are several. “All projects” opens the list, if you want to look at one alone. The page
calls a question an **ask**, and you can answer all of them [without the mouse](docs/run.md#answer-with-the-keyboard).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark) and (min-width: 601px)" srcset="assets/page-dark.png">
    <source media="(prefers-color-scheme: dark)" srcset="assets/page-phone-dark.png">
    <source media="(max-width: 600px)" srcset="assets/page-phone-light.png">
    <img src="assets/page-light.png" alt="The board with eight asks from four projects, each with the coloured mark of its project. The open one has a small bin in the list, to remove it, and is from the product agent of the garden shop: a small button “Explain better”, its reasons, a chart, two options, a field for your own answer, and a button to send." width="800">
  </picture>
</p>

## What an agent can show

To decide well, you have to understand the question first. When words aren't enough, an agent can show
it to you, and so build a bridge:

<p align="center">
  <img src="assets/bridge.svg" alt="Where do we open the second shop? On the left a wall of words: Mill Lane 12, €1,900 rent, 900 people, narrow gate, loud street. The agent shows each of them, as a map, bars, people, a gate that opens and a sound, and these are the stones of a bridge. You walk over it, see the shop and choose." width="800">
</p>

Both of these are on the real page. Press a place on the map to see its rent, how many people pass and
the way there. Open the gate to see whether it hits you.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/map-dark.png"><img src="assets/map-light.png" alt="A map of an invented town with the first shop and three places for the second. Mill Lane 12 is pressed: the way to it, its rent, the people who pass and the minutes on foot, each beside the other two places." width="400"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/gate-dark.png"><img src="assets/gate-light.png" alt="The gate of the yard from above, half open, in two ways. The one that swings out hits you where you stand, the one that slides doesn't." width="400"></picture>
</p>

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
one file of about 5 MB, from [keelboard's page on GitHub](https://github.com/innovestrum/keelboard/releases)
into `~/.local/bin`. Then it starts the board. [More about that](docs/agents.md#the-first-start).

**1. Install the plugin,** in a terminal, once for all your projects:

```sh
claude plugin marketplace add innovestrum/keelboard
claude plugin install keelboard@keelboard
```

**2. Open Claude Code** in any project. After your first message or two it says where the board is.

<!-- TODO(ADR-0023): the first release is out → this paragraph goes. -->
**There is no release yet, so nothing can be downloaded for now.** Type `/keelboard:settings` in Claude
Code instead: after your yes it builds the program on your computer and starts the board. That takes
[Rust](https://rustup.rs), a C compiler and a minute or two.

From then on the questions from every project are on the page, and each one says which project it is from.
You can also look at one project alone.

**You want something different in a project?** Type `/keelboard:settings` there. It shows how the board is set
and changes what you ask for: what your agents ask you about, opening the board on your phone too, or
leaving the project out.

You would rather do it yourself? [Install it by hand](docs/run.md#by-hand).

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
- **It is young.** This is version 0.1, and things still change.

Once you use it: [start and stop](docs/run.md#by-hand) · [what your agents ask you](docs/agents.md#what-you-are-asked-about) ·
[backups](docs/run.md#back-up-and-restore) · [upgrade](docs/run.md#upgrade) · [remove](docs/run.md#remove)

[Documents](docs/README.md) · [How to work on keelboard](docs/develop.md) · [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) © InnoVestrum
