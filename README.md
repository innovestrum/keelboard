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

keelboard is one small program, written in Rust. Your computer will hardly notice it: a board in use
took less than 0.2% of one processor core.

<p align="center">
  <img src="assets/light.svg" alt="Memory while it runs: Claude Code 67 to 172 MB, keelboard 5 MB, without Docker, with 100 asks. Size of the program: Claude Code 340 MB, keelboard 4.5 MB. The board starts in 120 ms, in Docker. Your answer, once you send it, gets to the agent in 3 ms, without Docker. The whole container is 7 MB, packed." width="800">
</p>

<sub>This is no race: Claude Code does the work, keelboard only holds the questions. Measured on
25 December 2026 on a Mac (M2 Max) beside Claude Code 2.1.358; its memory differs with the session. In
Docker, a board in use took up to 7.6 MB, Docker's own not counted. [How it was measured](docs/develop.md#how-light-and-fast-it-is)</sub>

## Install

For a Mac or Linux. You need [Docker](https://docs.docker.com/get-started/get-docker/) 25 or newer,
and on a Mac also [Rust](https://rustup.rs) and Apple's command line tools (`xcode-select --install`).
There is nothing finished to download yet: your computer builds the board and a small program for
your agents, a minute or two for each.

**1. Start the board:**

```sh
docker build -t keelboard https://github.com/innovestrum/keelboard.git
docker run -d --name keelboard --read-only -v keelboard-data:/data -p 127.0.0.1:8080:8080 keelboard
```

After a restart of your computer, `docker start keelboard` brings it back.

**2. Sign in.** Open <http://127.0.0.1:8080>. The page shows one command that makes your key. Run it
in your terminal, paste the key on the page, and save it in your password manager.

**3. Install the program for your agents:**

```sh
cargo install --git https://github.com/innovestrum/keelboard --locked
```

On Linux you don't need Rust: you can [copy the program out of Docker](docs/agents.md#install-it).

**4. Make a token for your agents.** It is their password for the board. `engineering` is the name
under which they ask; choose your own. Several agents can share one.

```sh
(umask 077 && docker exec keelboard keelboard role-token engineering > ~/engineering.token)
export KEELBOARD_TOKEN_FILE=~/engineering.token
```

Put the `export` line into your `~/.zshrc` or `~/.bashrc` too, or the next terminal won't know it. For
an agent in a desktop app or an editor, there is [a settings file](docs/agents.md#mcp-server).

**5. Connect the agent.** For Claude Code, in the folder of your project:

```sh
claude mcp add keelboard -- keelboard mcp
```

Any other agent that has a terminal can use keelboard too: tell it to read `keelboard --help`. So far
only Claude Code has been tried.

**6. Try it.** Start the agent in the same terminal and write: *“Ask me on keelboard which colour our
new button gets, and wait for my answer.”* The question comes up on the page by itself.

**7. Say what to ask.** Write into the `CLAUDE.md` or `AGENTS.md` of your project which decisions are
yours, and that the agent asks about them on keelboard and waits for you. Or take
[keelson](https://github.com/innovestrum/keelson), a small set of rules that tells agents **when** to
ask. keelboard is **where** they ask. Each works without the other.

## Good to know

- **It stays on your computer.** keelboard sends nothing to the internet, and only this computer can
  open the board until you [let in another one](docs/run.md#keys). Your agents still talk to
  their own AI service.
- **It doesn't call you.** There are no notifications yet. An open page shows a new question by itself.
- **An agent has to be there to get your answer.** It can wait for hours, but keelboard can't start
  one that you have closed. The answer stays on the board: tell the next agent to look there.
- **It makes a backup every day** on which something changes. They are in the same place as the board, so
  [put them in a folder of your own](docs/run.md#back-up-and-restore) to be safe.
- **One board is for one project.** Another project gets [its own](docs/run.md#more-than-one-board).
- **It is young.** This is version 0.1, and things still change. Here is how to
  [upgrade](docs/run.md#upgrade) and how to [remove](docs/run.md#remove) it.
- **It is not a task tracker, and it doesn't run your agents.** It only holds their questions and
  your answers.

[Documents](docs/README.md) · [How to work on keelboard](docs/develop.md) · [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) © InnoVestrum
