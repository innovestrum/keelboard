// What waits on the board, beside the chat (ADR-0030): a pane with all of it, and a line above the message box while a
// question of this very session is there. It only reads, by one request that the board holds until there is something
// else to show, and Claude gets nothing of it. Where anything is in the way, nothing is drawn and nothing is said.
import { linkTo, plain, speaker, taken } from './waiting.js'

const PANE = 'keelboard'
const SOON = 1_000
const LATER = 5_000
/** The hook that puts a question of the chat on the board begins when the turn is over. */
const AFTER_TURN = 20_000
/** So many asks the pane lists. Past the limits of a drawing Claude Code would show none at all. */
const MOST = 50
/** As long as Claude Code keeps a conversation. */
const KEPT = 30 * 24 * 60 * 60 * 1_000
/** In the plugin's own store, with the session behind it: the owner has closed the pane there. */
const CLOSED = 'closed:'

/** In the same way: where in the chat its questions stand, `{ at, links: [[<id of a message or call>, <id of an ask>]] }`. */
const LINKS = 'links:'
/** So many of them for each conversation, the newest. */
const MOST_LINKS = 100
const DIALOG = 'AskUserQuestion'

/** What the program has said: `{ board, language, words }`. */
let about = null
let hasAsked = false
let session = ''
/** The last that is known of the board: `{ isUp, projects }`. */
let seen = null
let version = null
let failures = 0
/** There while the board is being asked. */
let watching = null
/** One look is to come, whatever is drawn. */
let isDue = true
let isPaneDrawn = false
let isInTerminal = false
let isPaneClosed = false
/** By the last reply. While the board is off it may still have one, and nothing else would look for it. */
let hasOwn = false
/** The turns that run or have just ended, those of subagents too: they ask in the session's name. */
const turns = new Set()
/** What has a question on the board, by the id under which Claude Code draws it. It is the same in the next process. */
let links = new Map()
/** The main conversation's last turn, once it is over: when, and what Claude has answered. */
const turn = { over: 0, answer: null }
/** The messages with which the last turns ended, `{ id, text, over, isLinked }`, the newest first. */
let ends = []
/** So many: the hook that puts a question up can be later than the beginning of the next turn. */
const MOST_ENDS = 3
/** The message of this turn that was drawn last for the first time, `{ id, text }`, and the ids of all. */
let last = null
const drawn = new Set()
/** The calls that ask in a dialog: the id of each, with its questions. A hook adds to them that they are on the board. */
const dialogs = new Map()
/** `/board`, or the longer one if another plugin or a skill of the owner's has that. */
let command = null

/** The pane and the line read it, so a change of the board draws these two again and not the whole conversation. */
const CHANGES = { plugin: 'keelboard', key: 'changes' }
let changes = 0

const waits = () => (seen?.isUp ? seen.projects.flatMap(({ asks }) => asks) : [])
const ownOnes = () => waits().filter(({ question }) => question)
const isNeeded = () => isDue || isPaneDrawn || hasOwn || turns.size > 0
const say = (name, values) => speaker(about.words, about.language)(name, values)

/** The program finds the board as all other hooks of the plugin do. An older one, or none, says nothing. */
async function askProgram($) {
  const env = await $.process.hookEnv()
  const program = ['sh', $.plugin.root + '/run.sh', 'hook', 'pane']
  const { stdout } = await $.process.run(program, { env, timeoutMs: 15_000 })
  return stdout.trim() ? JSON.parse(stdout) : null
}

/** Once, and only where something can be drawn: not in `claude -p`. The app comes a moment after the start. */
async function begin($) {
  // In this order: the start and the app can come here together, and either may be the one that sees the app.
  if ((await $.session.surfaces()).length === 0 || hasAsked) return
  hasAsked = true
  session = await $.session.id()
  about = await askProgram($)
  if (!about) return
  watch($)
  await recall($)
}

/** The links of this conversation, from an earlier process. */
async function recall($) {
  const id = session
  const kept = await $.store.get(LINKS + id)
  // By now it can be at the next one.
  if (session !== id) return
  links = new Map([...(kept?.links ?? []), ...links])
  if (links.size > 0) $.ui.invalidate('ui.render')
}

/** When the turn is over and its last message is drawn, whichever comes first. */
function noteEnd() {
  if (!last?.text || !turn.answer?.endsWith(last.text)) return
  // It is drawn often. But one turn can also end twice with the same message, and with another box of the app.
  if (ends[0]?.id === last.id && ends[0].over === turn.over) return
  const others = ends.filter(({ id }) => id !== last.id)
  ends = [{ ...last, over: turn.over }, ...others].slice(0, MOST_ENDS)
}

/** The id under which this question is drawn, if that is known by now. */
function placeOf({ question, asked }) {
  if (asked.in === 'dialog') {
    return [...dialogs].findLast(([, texts]) => texts.some((text) => text.startsWith(question)))?.[0]
  }
  const said = ends.find(({ text }) => text.includes(question))
  if (said) return said.id
  // Its words stand only in the app's box, or with marks between them. The hook has put it up after the end of its
  // turn, so an older one is of an earlier turn.
  const [end] = ends
  return end?.over === turn.over && asked.at >= end.over && !end.isLinked ? end.id : undefined
}

/** Puts the link at each question that has come to the board from this chat. */
async function link($) {
  const found = new Map()
  for (const ask of ownOnes().filter(({ asked }) => asked)) {
    const place = placeOf(ask)
    const other = found.get(place)
    // Of several in one dialog the first. At a message the newest: it has taken the place of the one before.
    if (place && (!other || (ask.asked.in === 'message' && ask.asked.at > other.asked.at))) found.set(place, ask)
  }
  const isNew = ([place, { id, asked }]) => {
    if (!links.has(place)) return true
    const end = ends.find((one) => one.id === place)
    return links.get(place) !== id && asked.in === 'message' && asked.at >= end?.over
  }
  const added = [...found].filter(isNew)
  if (added.length === 0) return
  for (const [place, { id }] of added) {
    links.set(place, id)
    const end = ends.find((one) => one.id === place)
    if (end) end.isLinked = true
  }
  $.ui.invalidate('ui.render')
  await keepLinks($)
}

/** Like the next one it begins with whose it is: a moment later the process can be at another conversation. */
async function keepLinks($) {
  const [key, mine] = [LINKS + session, links]
  const at = await prune($)
  await $.store.set(key, { at, links: [...mine].slice(-MOST_LINKS) })
}

/** How far the words above the link stand in, in cells. */
function insetOf({ surface, component }) {
  // Behind a bullet.
  if (surface === 'terminal') return 2
  // The app's own 4 px, `--cds-assistant-message-text-inset`, which it gives to its paragraphs only: goes if that changes.
  return surface === 'desktop' && component === 'AssistantMessage' ? 0.5 : 0
}

/** Claude Code's own drawing with the link below, or without one as it is. */
async function withLink($, e, next) {
  const ask = about && links.get(e.requestId)
  const theirs = await next(e)
  if (!ask) return theirs
  const { Box, Text, Link } = $.ui.resolve(e)
  return Box({
    flexDirection: 'column',
    children: [
      theirs,
      Box({
        paddingLeft: insetOf(e),
        children: [Text({ dimColor: true, children: [Link({ href: linkTo(about.board, ask), label: say('pane.link') })] })],
      }),
    ],
  })
}

/** When it is known for the first time that there is a board, on or off. */
async function arrive($) {
  isPaneClosed = Boolean(await $.store.get(CLOSED + session))
  if (!isPaneClosed) await openPane($)
  const spec = { description: say('pane.command'), immediate: true }
  command = 'board'
  await $.command.register({ name: 'board', ...spec }).catch(() => {
    command = 'keelboard-board'
    return $.command.register({ name: 'keelboard-board', ...spec })
  })
}

/** Behind the tab of another pane, with nothing else to ask for. Only the terminal is known to say it. */
async function isHidden($) {
  if (isDue || hasOwn || turns.size > 0 || !isInTerminal) return false
  return !(await $.ui.panes()).some(({ id, isShown }) => id === PANE && isShown)
}

const openPane = ($) => $.ui.open({ id: PANE, title: say('board.name'), columns: 42 })

function show($, next) {
  if (JSON.stringify(next) === JSON.stringify(seen)) return
  seen = next
  changes += 1
  $.state.set(CHANGES, changes).catch(() => {})
}

/** One question to the board. With a version it answers once there is something else to show, or after 25 s. */
async function request($, mine) {
  const url = about.board + '/api/waiting' + (version ? '?since=' + version : '')
  const headers = { 'Keelboard-From': JSON.stringify({ session }) }
  const reply = $.http.stream(url, { headers, timeoutMs: 40_000 }, { signal: mine.signal })
  let body = ''
  for await (const piece of reply) body += piece.text
  const { ok, status } = await reply.result
  return ok ? JSON.parse(body) : { refused: status }
}

/** Asks from now on, unless somebody does already or nothing needs it. */
function watch($) {
  if (!about || watching || !isNeeded()) return
  watching = new AbortController()
  const mine = watching
  $.clock.after(1, () => look($, mine))
}

function rest() {
  if (isNeeded()) return
  watching?.abort()
  watching = null
}

async function look($, mine) {
  if (watching !== mine) return
  if (await isHidden($)) {
    // Whether it is drawn anew when it comes to the front, Claude Code doesn't promise.
    $.clock.after(SOON, () => look($, mine))
    return
  }
  let pause = SOON
  const isFirst = seen === null
  try {
    const reply = await request($, mine)
    if (watching !== mine) return
    if (reply.refused < 500 && isFirst) {
      // An older board, or one that takes a key: it isn't for this pane.
      about = null
      watching = null
      return
    }
    if (reply.refused) throw new Error('the board says ' + reply.refused)
    const projects = taken(reply)
    failures = 0
    version = reply.version
    isDue = false
    // A board that is started elsewhere can speak another one than the program knows of.
    about.language = reply.language
    show($, { isUp: true, projects })
    hasOwn = ownOnes().length > 0
    await link($).catch(() => {})
  } catch {
    if (watching !== mine) return
    // Without a version it answers at once when it is back.
    version = null
    failures += 1
    // One failure is a restart. Two are a board that is off.
    if (failures > 1) {
      isDue = false
      show($, { isUp: false })
      pause = LATER
    }
  }
  // Without a pane or a command there is still the line.
  if (isFirst && seen) await arrive($).catch(() => {})
  if (watching !== mine) return
  if (isNeeded()) $.clock.after(pause, () => look($, mine))
  else watching = null
}

/** The process is at another conversation now. */
async function moveTo($, { session_id: id, source }) {
  session = id
  turn.answer = null
  last = null
  ends = []
  // A fork begins with all that was said before.
  if (source !== 'fork') links = new Map()
  if (!about) return
  if (source === 'fork' && links.size > 0) await keepLinks($)
  else await recall($)
  if (session !== id) return
  watching?.abort()
  watching = null
  version = null
  hasOwn = false
  isDue = true
  watch($)
  if (source !== 'resume') {
    // The same window goes on, and what is closed there stays so.
    if (isPaneClosed) await keepClosed($)
    return
  }
  const wasClosed = Boolean(await $.store.get(CLOSED + id))
  if (session !== id) return
  isPaneClosed = wasClosed
  if (!isPaneClosed) return openPane($)
  isPaneDrawn = false
  await $.ui.close({ id: PANE })
}

async function keepClosed($) {
  const key = CLOSED + session
  await $.store.set(key, await prune($))
}

/** Takes out of the store what is older than any conversation. Returns the time. */
async function prune($) {
  const now = await $.clock.now()
  for (const key of await $.store.keys()) {
    const kept = await $.store.get(key)
    if (now - (kept?.at ?? kept) > KEPT) await $.store.delete(key)
  }
  return now
}

export function register(on) {
  on('session.start', ($, e, next) => {
    // Beside the start, which waits for nothing of it.
    $.clock.after(1, () => begin($).catch(() => {}))
    return next(e)
  })

  on('session.attach', ($, e, next) => {
    $.clock.after(1, () => begin($).catch(() => {}))
    return next(e)
  })

  on('classic.SessionStart', { source: ['clear', 'resume', 'fork'] }, async ($, e, next) => {
    await moveTo($, e).catch(() => {})
    return next(e)
  })

  // While Claude works, something can go up at any moment. Else nothing is asked with the pane closed.
  on('turn.start', ($, e, next) => {
    turns.add(e.turnId)
    if (!e.agentId) {
      turn.answer = null
      last = null
    }
    watch($)
    return next(e)
  })

  // Before the hook that puts the question up, which gets the same message.
  on('classic.Stop', async ($, e, next) => {
    turn.over = await $.clock.now()
    turn.answer = plain(e.last_assistant_message)
    noteEnd()
    $.clock.after(1, () => link($).catch(() => {}))
    return next(e)
  })

  on('turn.complete', ($, e, next) => {
    $.clock.after(AFTER_TURN, () => {
      turns.delete(e.turnId)
      rest()
    })
    return next(e)
  })

  on('command.run', { command: ['board', 'keelboard-board'] }, async ($, e, next) => {
    // Under the short name it can be somebody else's.
    if (!about || e.command !== command) return next(e)
    isPaneClosed = false
    await $.store.delete(CLOSED + session)
    await openPane($)
    if (!seen?.isUp) {
      // It may have moved to another port.
      $.clock.after(1, async () => {
        about = (await askProgram($)) ?? about
      })
    }
    return {}
  })

  on('ui.close', { id: PANE }, async ($, e, next) => {
    const closed = await next(e)
    isPaneDrawn = false
    rest()
    if (e.origin?.kind === 'person') {
      isPaneClosed = true
      await keepClosed($)
    }
    return closed
  })

  on('ui.render', { component: 'AssistantMessage' }, ($, e, next) => {
    const { requestId: id } = e
    if (!drawn.has(id) || id === last?.id) {
      const isNew = !drawn.has(id)
      drawn.add(id)
      last = { id, text: plain(e.props.text) }
      noteEnd()
      // The question can be on the board by now.
      if (isNew && turn.answer) $.clock.after(1, () => link($).catch(() => {}))
    }
    return withLink($, e, next)
  })

  // The dialog itself says where it is, too. What stays of it in the chat is the answer.
  on('ui.render', { component: ['ToolUse', 'ToolResult'], props: { tool: DIALOG } }, ($, e, next) => {
    const { tool_use_id: id, input } = e.props
    if (e.component === 'ToolResult') return withLink($, e, next)
    if (!dialogs.has(id)) {
      const questions = Array.isArray(input?.questions) ? input.questions : []
      dialogs.set(id, questions.map((one) => plain(one?.question)))
      $.clock.after(1, () => link($).catch(() => {}))
    }
    return next(e)
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    await $.state.get(CHANGES)
    const own = ownOnes()
    if (own.length === 0 || e.props.hasSurvey) return next(e)
    const { Box, Text, Link } = $.ui.resolve(e)
    const [{ id, question }] = own
    const text = own.length === 1 ? say('pane.own', { question }) : say('pane.owns', { n: own.length })
    return Box({
      flexDirection: 'row',
      columnGap: 1,
      children: [
        Box({ flexShrink: 1, minWidth: 0, children: [Text({ dimColor: true, wrap: 'truncate', children: [text] })] }),
        Box({ flexShrink: 0, children: [Text({ children: ['· ', Link({ href: linkTo(about.board, id), label: say('pane.open') })] })] }),
      ],
    })
  })

  on('ui.render', { component: 'Pane' }, async ($, e, next) => {
    if (e.requestId !== PANE) return next(e)
    isPaneDrawn = true
    isInTerminal = e.surface === 'terminal'
    watch($)
    await $.state.get(CHANGES)
    const { Box, Text, Link } = $.ui.resolve(e)
    const line = (text, props = {}) => Text({ ...props, children: [text] })

    if (!seen) return line(about ? say('pane.looking') : '…', { dimColor: true })
    if (!seen.isUp) return line(say('pane.off'), { dimColor: true })
    const all = waits()
    const count = all.length
    const drawn = new Set(all.slice(0, MOST))
    const summary = count ? say('list.waitingAll', { n: count }) : say('list.nothingShort')
    if (e.props.placement === 'widget') return line(summary)

    return Box({
      flexDirection: 'column',
      rowGap: 1,
      children: [
        Box({
          flexDirection: 'row',
          flexWrap: 'wrap',
          // Not at the right edge: in the app that was cut.
          columnGap: 2,
          children: [
            line(summary, count ? { weight: 'semibold' } : { dimColor: true }),
            Text({ children: [Link({ href: linkTo(about.board), label: say('pane.all') })] }),
          ],
        }),
        ...seen.projects.filter(({ asks }) => asks.some((one) => drawn.has(one))).map(({ name, asks }) =>
          Box({
            flexDirection: 'column',
            // A step for the app. The terminal has no room smaller than a row.
            rowGap: 'xs',
            children: [
              line(name || say('project.none'), { dimColor: true, size: 'caption' }),
              ...asks.filter((one) => drawn.has(one)).map(({ id, title, who }) =>
                Box({
                  flexDirection: 'column',
                  children: [
                    Text({ maxLines: 3, children: [Link({ href: linkTo(about.board, id), label: title })] }),
                    ...(who ? [line(who, { dimColor: true, size: 'caption' })] : []),
                  ],
                }),
              ),
            ],
          }),
        ),
        ...(count > MOST ? [line(say('pane.more', { n: count - MOST }), { dimColor: true })] : []),
      ],
    })
  })
}
