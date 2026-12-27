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

<p align="center">
  <img src="assets/round.svg" alt="1. The agent asks: “Do we keep guest orders?” 2. You see two options and choose “Keep them”, which the agent recommends. 3. The agent gets the answer, writes it down and goes on." width="800">
</p>

This is the real page, with questions from a small garden shop. On the left is everything that waits
for you. The page calls a question an **ask**. You can answer all of them
[without the mouse](docs/run.md#answer-with-the-keyboard).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark) and (min-width: 601px)" srcset="assets/page-dark.png">
    <source media="(prefers-color-scheme: dark)" srcset="assets/page-phone-dark.png">
    <source media="(max-width: 600px)" srcset="assets/page-phone-light.png">
    <img src="assets/page-light.png" alt="The board: a list of thirteen asks from three roles, the open one with its reasons and a chart, two numbered options, a field for your own answer, a list of the keys, and a button to send." width="800">
  </picture>
</p>

## What an agent can show

Some questions need more than words. An agent can show you:

- **Before and after:** two pictures side by side, or one in place of the other at a click.
- **A gallery:** several pictures, clips or sounds, and you choose one.
- **A table:** the numbers behind each option.
- **A form of its own:** when nothing else fits, the agent writes a small form for your question,
  like the one with the slider. It is shut off from the rest of the page, and only you can send.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/compare-dark.png"><img src="assets/compare-light.png" alt="The old and the new basket of the shop side by side, with a button for each." width="400"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/gallery-dark.png"><img src="assets/gallery-light.png" alt="Three layouts for the page of a plant: one large, all three in a row below it, each with its own button." width="400"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/table-dark.png"><img src="assets/table-light.png" alt="A table of who pays for the delivery of large plants: orders, cost and what is left for the shop." width="400"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/form-dark.png"><img src="assets/form-light.png" alt="A slider for the order value from which delivery is free, with the number of orders and the cost for each value." width="400"></picture>
</p>

## Light as a feather

keelboard is one small program, written in Rust. Your computer will hardly notice it.

<p align="center">
  <img src="assets/light.svg" alt="Memory while it runs: Claude Code 67 to 172 MB, keelboard 5 MB, without Docker, with 100 asks. Size of the program: Claude Code 340 MB, keelboard 4.5 MB. The board starts in 120 ms, in Docker. Your answer, once you send it, gets to the agent in 3 ms, without Docker. A board in use, in Docker, takes less than 0.2% of one processor core. The whole container is 7 MB, packed." width="800">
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
- **The board starts with Claude Code,** and stays when you close it. After a restart of the computer it is
  back once you open Claude Code, and not before.
- **You say what to ask.** Type `/keelboard:settings` in a project and say which decisions are yours. After
  your yes on the board each new session there goes by your words. [keelson](https://github.com/innovestrum/keelson), a small set of rules that tells agents **when** to ask,
  goes further. keelboard is **where** they ask. Each works without the other.
- **Other agents** can use it too, if they have a terminal: [how](docs/agents.md). So far only Claude Code
  has been tried.
- **It doesn't call you.** There are no notifications yet. An open page shows a new question by itself.
- **An agent has to be there to get your answer.** It can wait for hours, but keelboard can't start
  one that you have closed. The answer stays on the board: tell the next agent to look there.
- **It makes a backup every day** on which something changes. They are in the same place as the board, so
  [put them in a folder of your own](docs/run.md#back-up-and-restore) to be safe.
- **One board is for all your projects.** The agents of a project see only their own questions. You can
  leave a project out, or give it [a board of its own](docs/run.md#more-than-one-board).
- **It is young.** This is version 0.1, and things still change. Here is how to
  [upgrade](docs/run.md#upgrade) and how to [remove](docs/run.md#remove) it.
- **It is not a task tracker, and it doesn't run your agents.** It only holds their questions and
  your answers.

[Documents](docs/README.md) · [How to work on keelboard](docs/develop.md) · [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) © InnoVestrum
