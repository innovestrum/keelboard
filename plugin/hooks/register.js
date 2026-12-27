// What waits on the board, beside the chat (ADR-0030): a pane with all of it, and a line above the message box while a
// question of this very session is there. It only reads, by one request that the board holds until there is something
// else to show, and Claude gets nothing of it. Where anything is in the way, nothing is drawn and nothing is said.
import { linkTo, speaker, taken } from './waiting.js'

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
/** `/board`, or the longer one if another plugin or a skill of the owner's has that. */
let command = null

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
  if (about) watch($)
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
  $.ui.invalidate('ui.render')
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
  if (!about) return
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
  isPaneClosed = Boolean(await $.store.get(CLOSED + session))
  if (!isPaneClosed) return openPane($)
  isPaneDrawn = false
  await $.ui.close({ id: PANE })
}

async function keepClosed($) {
  const now = await $.clock.now()
  await $.store.set(CLOSED + session, now)
  for (const key of await $.store.keys()) {
    if (key.startsWith(CLOSED) && now - (await $.store.get(key)) > KEPT) await $.store.delete(key)
  }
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

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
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
