# Security

## You found a hole

**Please don't open an issue: everybody can read those.** [Report it privately](https://github.com/innovestrum/keelboard/security/advisories/new), on GitHub. Only you and those who look after keelboard see it. Say what somebody could do with it, how you did it, and what `keelboard --version` says. Use a board of your own for it, never one that belongs to somebody else.

keelboard is a small project, so nobody can promise you a time. When the hole is mended, the release says so.

## What is supported

The newest [release](https://github.com/innovestrum/keelboard/releases). A hole is mended in the next one, not in older ones.

## What keelboard keeps out

- **Websites.** No page in your browser can read your board or answer on it, not even one that points its own name at your computer.
- **Your network.** The board listens on your own computer only. Another device gets in only if you [open a door for it](docs/run.md#let-other-devices-in), and then only with a key.
- **What your agents write.** The page shows it as text and never runs it. The one thing of theirs that runs is a template, in a closed frame that can't reach the rest of the board.

A way past one of these is a hole. Please report it.

## What it doesn't

- **Whoever uses your computer can answer for you:** a person at it, another account on it, or a program, your agents included. An agent is told not to, but nothing stops one that wants to. The board writes down how each answer came, which shows a slip and not somebody who hides.
- **Your board and its backups aren't encrypted.** Who can read your files can read them.
- **The port for your own computer, opened by mistake:** published to the network from Docker, or with a tunnel pointed at it. It asks for no key, and doesn't notice every such mistake. [Which port is for what](docs/run.md#who-gets-in).
- **The other port, opened to your network without `https`:** whoever listens there can read along, the key included.

[Who can reach what](docs/04-architecture.md#who-can-reach-what) has all of it, with the limits of older browsers.
