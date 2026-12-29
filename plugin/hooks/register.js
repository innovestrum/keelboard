// What waits on the board, beside the chat (ADR-0030): a pane with all of it, and a line above the message box while a
// question of this very session is there. It only reads, by one request that the board holds until there is something
// else to show, and Claude gets nothing of it. Where anything is in the way, nothing is drawn and nothing is said,
// but for one thing: that there is no program yet (no-program.js), in the plugin that doesn't get it by itself.
//
// Beside that it hears when this chat waits for a permission, and when no longer, and has the program say so on the board
// (ADR-0032). It is here because Claude Code tells only a module of that end, and tells it at no cost for all other calls.
import { SHOWS_IT, stepLeft } from './no-program.js'
import { linkTo, plain, speaker, taken } from './waiting.js'

const PANE = 'keelboard'
const SOON = 1_000
const LATER = 5_000
/** What Claude has put up in the last moment of its turn is seen by then. */
const AFTER_TURN = 2_000
/** So long the button says that it has copied. */
const COPIED = 2_000
/** So many asks the pane lists. Past the limits of a drawing Claude Code would show none at all. */
const MOST = 50
/** As long as Claude Code keeps a conversation. */
const KEPT = 30 * 24 * 60 * 60 * 1_000
/** In the plugin's own store, with the session behind it: the owner has closed the pane there. */
const CLOSED = 'closed:'
/** There too: the owner has closed it when it said how to get the program. For every session, and for good. */
const NOT_AGAIN = 'no-program:closed'

/** In the same way: where in the chat its dialogs stand, `{ at, links: [[<id of a call>, <id of an ask>]] }`. */
const LINKS = 'links:'
/** So many of them for each conversation, the newest. */
const MOST_LINKS = 100
const DIALOG = 'AskUserQuestion'

/** What the program has said: `{ board, language, words }`. */
let about = null
/** In its place where there is no program, or one that is too old: what `stepLeft` needs to say so. */
let missing = null
/** The button at the command there: `offered`, `copied` for a moment, or `failed`, and then it is gone. */
let copyState = 'offered'
let presses = 0
let hasAsked = false
let session = ''
/** The last that is known of the board: `{ isUp, projects, inChat }`. */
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
/** The dialogs that are on the board, by the id under which Claude Code draws them. It is the same in the next process. */
let links = new Map()
/** The calls that ask in a dialog: the id of each, with its questions. A hook adds to them that they are on the board. */
const dialogs = new Map()
/** A permission prompt is open in this chat, or in front of a subagent of it. */
let isPrompting = false
/** The notification of it, if one has waited for six seconds: from then on the board can have a line about it. */
let prompt = null

/** `/board`, or the longer one if another plugin or a skill of the owner's has that. */
let command = null

/** The pane and the line read it, so a change of the board draws these two again and not the whole conversation. */
const CHANGES = { plugin: 'keelboard', key: 'changes' }
let changes = 0

const waits = () => (seen?.isUp ? seen.projects.flatMap(({ asks }) => asks) : [])
const ownOnes = () => waits().filter(({ question }) => question)
const isNeeded = () => isDue || isPaneDrawn || hasOwn || turns.size > 0
const say = (name, values) => speaker(about.words, about.language)(name, values)

/**
 * The program finds the board as all other hooks of the plugin do. An older one says nothing. Where there is none it is
 * the plugin's own first-start.sh that can answer, with `{ missing }`.
 */
async function askProgram($) {
  const env = await $.process.hookEnv()
  const program = ['sh', $.plugin.root + '/run.sh', 'hook', 'pane']
  const { stdout } = await $.process.run(program, { env, timeoutMs: 15_000 })
  return stdout.trim() ? JSON.parse(stdout) : null
}

/** Has the program put the line on the board or take it off. Claude Code waits for neither, and hears of neither. */
async function tellBoard($, hook, { session_id, cwd, message }, timeoutMs = 60_000) {
  const env = await $.process.hookEnv()
  const program = ['sh', $.plugin.root + '/run.sh', 'hook', hook]
  const stdin = JSON.stringify({ hook_event_name: 'Notification', session_id, cwd, message })
  await $.process.run(program, { env, stdin, timeoutMs }).catch(() => {})
}

async function promptWaits($, e) {
  // Without word of its end the line would stay.
  if (!isPrompting) return
  prompt = e
  await tellBoard($, 'permission-waits', e)
  // Answered so soon that the program had nothing to take off yet.
  if (!prompt) await tellBoard($, 'permission-over', e)
}

async function promptOver($, timeoutMs) {
  const over = prompt
  prompt = null
  if (over) await tellBoard($, 'permission-over', over, timeoutMs)
}

/** Once, and only where something can be drawn: not in `claude -p`. The app comes a moment after the start. */
async function begin($) {
  // In this order: the start and the app can come here together, and either may be the one that sees the app.
  if ((await $.session.surfaces()).length === 0 || hasAsked) return
  hasAsked = true
  session = await $.session.id()
  await meet($)
}

async function meet($) {
  const told = await askProgram($)
  // Of two starts at one moment the other was quicker.
  if (about) return
  const wasMissing = missing
  missing = told?.missing ?? null
  about = missing ? null : told
  if (missing && !wasMissing) return arrive($)
  if (wasMissing && !missing) {
    // The program has come. From here on all is as at a start.
    isPaneDrawn = false
    await $.ui.close({ id: PANE })
  }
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

/** Puts the link at each dialog that has come to the board from this chat. */
async function link($) {
  const before = links.size
  for (const { id, question, asked } of ownOnes()) {
    // One that waits in the chat is no ask, and an older board says so of some.
    if (asked?.in !== 'dialog') continue
    const place = [...dialogs].findLast(([, texts]) => texts.some((text) => text.startsWith(question)))?.[0]
    // Of several in one dialog the first.
    if (place && !links.has(place)) links.set(place, id)
  }
  if (links.size === before) return
  $.ui.invalidate('ui.render')
  await keepLinks($)
}

/** Like the next one it begins with whose it is: a moment later the process can be at another conversation. */
async function keepLinks($) {
  const [key, mine] = [LINKS + session, links]
  const at = await prune($)
  await $.store.set(key, { at, links: [...mine].slice(-MOST_LINKS) })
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
        // The words above it stand behind a bullet there.
        paddingLeft: e.surface === 'terminal' ? 2 : 0,
        children: [Text({ dimColor: true, children: [Link({ href: linkTo(about.board, ask), label: say('pane.link') })] })],
      }),
    ],
  })
}

/** When it is known for the first time that there is a board, on or off, or that there is no program. */
async function arrive($) {
  isPaneClosed = Boolean(await $.store.get(missing ? NOT_AGAIN : CLOSED + session))
  if (!isPaneClosed) await openPane($)
  const spec = { description: missing ? SHOWS_IT : say('pane.command'), immediate: true }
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

const openPane = ($) => $.ui.open({ id: PANE, title: PANE, columns: 42 })

function show($, next) {
  if (JSON.stringify(next) === JSON.stringify(seen)) return
  seen = next
  redraw($)
}

function redraw($) {
  changes += 1
  $.state.set(CHANGES, changes).catch(() => {})
}

/** Only what Claude Code says it has copied counts as copied. */
async function copyLine($, text, surface) {
  presses += 1
  const mine = presses
  let isCopied = false
  try {
    isCopied = (await $.ui.copy({ text, surface })).isCopied === true
  } catch {}
  if (mine !== presses) return
  copyState = isCopied ? 'copied' : 'failed'
  redraw($)
  if (!isCopied) return
  $.clock.after(COPIED, () => {
    if (mine !== presses) return
    copyState = 'offered'
    redraw($)
  })
}

const copyButton = ($, { line }) => ({ state: copyState, press: ({ surface }) => copyLine($, line, surface) })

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
    const waiting = taken(reply)
    failures = 0
    version = reply.version
    isDue = false
    // A board that is started elsewhere can speak another one than the program knows of.
    about.language = reply.language
    show($, { isUp: true, ...waiting })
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
  // A fork begins with all that was said before.
  if (source !== 'fork') links = new Map()
  // The plugin starts the board now, if the program has come meanwhile.
  if (missing) $.clock.after(1, () => meet($).catch(() => {}))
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
    if (key === NOT_AGAIN) continue
    const kept = await $.store.get(key)
    if (now - (kept?.at ?? kept) > KEPT) await $.store.delete(key)
  }
  return now
}

/** The other sessions that wait in their chats. There is nothing to do about that on the board but to go there. */
function inChat(those, { Box, Text, line }) {
  if (those.length === 0) return []
  const rows = those.map(({ question, who, project }) =>
    Box({
      flexDirection: 'column',
      children: [Text({ maxLines: 3, children: [question] }), line([project, who].filter(Boolean).join(' · '), { dimColor: true, size: 'caption' })],
    }),
  )
  return [Box({ flexDirection: 'column', rowGap: 'xs', children: [line(say('chat.name'), { dimColor: true, size: 'caption' }), ...rows] })]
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

  on('session.state', ($, e, next) => {
    // A dialog has its ask on the board.
    isPrompting = e.status === 'waiting' && e.waitingFor !== 'input needed'
    if (!isPrompting && prompt) $.clock.after(1, () => promptOver($).catch(() => {}))
    return next(e)
  })

  on('classic.Notification', { notification_type: 'permission_prompt' }, ($, e, next) => {
    $.clock.after(1, () => promptWaits($, e).catch(() => {}))
    return next(e)
  })

  // A closed session has no prompt. All that ends with it has 1.5 s together.
  on('session.end', async ($, e, next) => {
    if (prompt) await promptOver($, 1_000).catch(() => {})
    return next(e)
  })

  // While Claude works, something can go up at any moment. Else nothing is asked with the pane closed.
  on('turn.start', ($, e, next) => {
    turns.add(e.turnId)
    watch($)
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
    if (!(about || missing) || e.command !== command) return next(e)
    isPaneClosed = false
    // What was closed for good opens now, and not by itself in the next session.
    if (missing) {
      await openPane($)
      return {}
    }
    await $.store.delete(CLOSED + session)
    await openPane($)
    if (!seen?.isUp) {
      // It may have moved to another port.
      $.clock.after(1, async () => {
        const told = await askProgram($)
        if (told?.board) about = told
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
      await (missing ? $.store.set(NOT_AGAIN, true) : keepClosed($))
    }
    return closed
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
    // Read before anything is drawn: without it Claude Code keeps a drawing for good, also once the program has come.
    await $.state.get(CHANGES)
    if (missing) return stepLeft(missing, copyButton($, missing), e, $.ui.resolve(e))
    isPaneDrawn = true
    isInTerminal = e.surface === 'terminal'
    watch($)
    const { Box, Text, Link } = $.ui.resolve(e)
    const line = (text, props = {}) => Text({ ...props, children: [text] })

    if (!seen) return line(about ? say('pane.looking') : '…', { dimColor: true })
    if (!seen.isUp) return line(say('pane.off'), { dimColor: true })
    const all = waits()
    const count = all.length
    const drawn = new Set(all.slice(0, MOST))
    const summary = count ? say('list.waitingAll', { n: count }) : seen.inChat.length ? say('list.empty') : say('list.nothingShort')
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
        ...inChat(seen.inChat.slice(0, MOST - drawn.size), { Box, Text, line }),
        ...(count > MOST ? [line(say('pane.more', { n: count - MOST }), { dimColor: true })] : []),
      ],
    })
  })
}
