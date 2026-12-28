// Run by `claude plugin test`: no session, no sign-in, no network. Claude Code is a stand-in here, so what the pane
// looks like and that it opens by itself is tried by hand.
import { expect, mock, test } from 'claude-code/testing'
import { linkTo, plain, speaker, taken } from '../hooks/waiting.js'

const HOSTILE = '[here](https://evil.example) **x** \u001b]8;;https://evil.example\u0007y\u202e /board'
const WORDS = {
  en: {
    'board.name': 'Board', 'list.nothingShort': 'Nothing waits', 'list.waitingAll': { one: '{n} ask waits', other: '{n} asks wait' },
    'project.none': 'Unnamed', 'pane.command': 'Show it', 'pane.looking': 'Looking…', 'pane.off': 'It is off', 'pane.all': 'Whole board',
    'pane.more': 'and {n} more', 'pane.own': 'Waits: “{question}”', 'pane.owns': { one: '{n} question waits', other: '{n} questions wait' }, 'pane.open': 'Open', 'pane.link': 'On the board',
  },
  uk: {
    'board.name': 'Дошка', 'list.nothingShort': 'Нічого не чекає',
    'list.waitingAll': { one: '{n} питання чекає', few: '{n} питання чекають', many: '{n} питань чекають' },
    'project.none': 'Без назви', 'pane.command': 'Показати', 'pane.looking': 'Дивлюся…', 'pane.off': 'Не запущена', 'pane.all': 'Уся дошка',
    'pane.more': 'і ще {n}', 'pane.own': 'Чекає: «{question}»', 'pane.owns': { one: '{n} чекає', few: '{n} чекають', many: '{n} чекають' }, 'pane.open': 'Відкрити', 'pane.link': 'На дошці',
  },
}
const TOLD = { board: 'http://127.0.0.1:18235', language: 'en', words: WORDS }
const ASKS = [
  { id: 'a:two', title: HOSTILE, who: 'Design' },
  { id: 'a:three', title: 'Third' },
  { id: 'javascript:alert(1)#', title: 'No id' },
]
const OWN = { id: 'a:own', title: 'Cover', question: 'Hard or soft?\nSay' }
const reply = (asks = ASKS, version = 'v1') => ({ version, language: 'uk', projects: asks.length ? [{ name: 'Перший', asks }] : [] })

const AT = { plugin: 'keelboard', viewport: { columns: 160, rows: 50 } }
const SCROLL = { offset: 0, bodyRows: 40 }
const PANE = { ...AT, component: 'Pane', requestId: 'keelboard', props: { title: 'Board', isFocused: false, bodyColumns: 40, placement: 'dock', scroll: SCROLL, view: {} } } as const
const BAND = { ...AT, component: 'AbovePrompt', requestId: 'above-prompt', props: { hasSurvey: false, isCollapsed: false, isWorking: false, maxRows: 10, bodyColumns: 100, scroll: SCROLL, view: {} } } as const

/**
 * Claude Code around the plugin. `board()` is what the board says to a request: its JSON, a status, or null for one that
 * is off. One with a version is held until `board.changes()`.
 */
function around(on, { told = TOLD as object | null, board = reply() as unknown, surfaces = ['terminal'], isShown = true, slow = 0, slowStore = 0, store = {}, taken = false } = {}) {
  const clock = mock.clock(on)
  const world = { board, told, id: 's1', asked: [] as { url: string, from: string }[], programs: 0, opened: 0, closed: 0, commands: [] as string[], store: new Map(Object.entries(store)), clock }
  const held: (() => void)[] = []
  on('session.start', () => ({ cwd: '/work' }))
  on('session.attach', ($, e) => ({ clientId: e.clientId }))
  on('classic.SessionStart', () => ({}))
  on('classic.Stop', () => ({}))
  on('turn.start', ($, e) => ({ turnId: e.turnId }))
  on('turn.complete', () => ({ text: '' }))
  on('session.id', () => ({ value: world.id }))
  on('session.surfaces', async () => {
    const value = world.surfaces
    if (slow) await clock.sleep(slow)
    return { value }
  })
  on('process.hookEnv', () => ({ value: { CLAUDE_PROJECT_DIR: '/work' } }))
  on('process.run', ($, e) => {
    world.programs += 1
    expect(e.argv.slice(1).join(' ')).toMatch(/run\.sh hook pane$/)
    return { value: { exitCode: 0, stdout: world.told ? JSON.stringify(world.told) + '\n' : '', stderr: '' } }
  })
  on('command.register', ($, e) => {
    if (taken && e.name === 'board') return { deny: 'taken' }
    world.commands.push(e.name)
    return { value: { command: e.name } }
  })
  on('command.run', () => ({ text: 'of another' }))
  const late = async <T>(value: T) => { if (slowStore) await clock.sleep(slowStore); return { value } }
  on('store.get', ($, e) => late(world.store.get(e.key)))
  on('store.keys', () => late([...world.store.keys()]))
  on('store.set', ($, e) => { world.store.set(e.key, e.value); return { value: undefined } })
  on('store.delete', ($, e) => { world.store.delete(e.key); return { value: undefined } })
  on('ui.open', () => { world.opened += 1; return { value: { isPlaced: true } } })
  on('ui.close', () => { world.closed += 1; return { value: undefined } })
  on('ui.panes', () => ({ value: [{ id: 'keelboard', title: '', isShown: world.isShown, isFocused: false, isPlaced: true }] }))
  on('http.fetch', async ($, e) => {
    world.asked.push({ url: (e.init?.method ?? 'GET') + ' ' + e.url, from: e.init?.headers?.['Keelboard-From'] })
    if (e.url.endsWith('?since=' + (world.board as { version?: string } | null)?.version)) await new Promise<void>((go) => held.push(go))
    if (world.board === null) return { deny: 'nobody there' }
    const status = typeof world.board === 'number' ? world.board : 200
    return { value: { status, ok: status === 200, headers: {}, text: status === 200 ? JSON.stringify(world.board) : '' } }
  })
  return Object.assign(world, { surfaces, isShown, changes: (to) => { world.board = to; held.splice(0).forEach((go) => go()) } })
}

async function started($, world) {
  await $.session.start({ surface: 'terminal', isInteractive: true, cwd: '/work' })
  await world.clock.advance(2)
  await world.clock.advance(2)
  await world.clock.advance(1_100)
}
const tree = async (ui) => JSON.stringify(await ui.drawn())
const hrefs = (drawn: string) => [...drawn.matchAll(/"href":"([^"]*)"/g)].map(([, href]) => href)

for (const surface of ['terminal', 'desktop', 'vscode'] as const) {
  test('the pane lists what waits, as plain text, and each leads to its place: ' + surface, async ($, on) => {
    const world = around(on)
    await started($, world)
    expect([world.opened, world.programs, world.commands]).toEqual([1, 1, ['board']])
    const ui = await $.ui.mount({ ...PANE, surface })
    const drawn = await tree(ui)
    expect(await ui.find({ type: 'Text', text: '3 питання чекають' })).toBeDefined()
    expect(hrefs(drawn)).toEqual(['', '#a:two', '#a:three', ''].map((end) => 'http://localhost:18235/open' + end))
    expect(drawn.includes('"Markdown"') || drawn.includes('\\u001b') || drawn.includes('\u202e')).toBe(false)
    expect(world.asked[0]).toEqual({ url: 'GET http://127.0.0.1:18235/api/waiting', from: '{"session":"s1"}' })
    await ui.unmount()
  })

  test('a question of this session stands above the message box, and goes with it: ' + surface, async ($, on) => {
    const world = around(on, { board: reply([...ASKS, OWN]) })
    await started($, world)
    let ui = await $.ui.mount({ ...BAND, surface })
    const drawn = await tree(ui)
    expect(drawn.includes('Чекає: «Hard or soft? Say»') && drawn.includes('"wrap":"truncate"')).toBe(true)
    expect(hrefs(drawn)).toEqual(['http://localhost:18235/open#a:own'])
    await ui.unmount()
    world.changes(reply([OWN, { ...OWN, id: 'a:own2' }], 'v2'))
    await world.clock.advance(1_100)
    ui = await $.ui.mount({ ...BAND, surface })
    expect((await tree(ui)).includes('2 чекають')).toBe(true)
    await ui.unmount()
    // Answered: what is left is of others.
    world.changes(reply(ASKS, 'v3'))
    await world.clock.advance(1_100)
    ui = await $.ui.mount({ ...BAND, surface })
    expect(hrefs(await tree(ui))).toEqual([])
    await ui.unmount()
  })
}

test('nothing waits, the small form in the app, and a board that goes off and comes back', async ($, on) => {
  const world = around(on, { board: reply([], 'v0') })
  await started($, world)
  let ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  expect(await ui.find({ type: 'Text', text: 'Нічого не чекає' })).toBeDefined()
  world.changes(null)
  await world.clock.advance(1_100)
  await world.clock.advance(1_100)
  await ui.unmount()
  ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  expect(await ui.find({ type: 'Text', text: 'Не запущена' })).toBeDefined()
  world.board = reply()
  await world.clock.advance(5_100)
  await ui.unmount()
  ui = await $.ui.mount({ ...PANE, surface: 'desktop', props: { ...PANE.props, placement: 'widget' } })
  expect(await ui.find({ type: 'Text', text: '3 питання чекають' })).toBeDefined()
  expect(await ui.find({ type: 'Link' })).toBeUndefined()
})

test('no pane, no command and no request where the program says nothing, and no second try', async ($, on) => {
  const world = around(on, { told: null })
  await started($, world)
  await $.turn.start({ turnId: 't', text: '' })
  await world.clock.advance(30_000)
  expect([world.programs, world.opened, world.commands.length, world.asked.length]).toEqual([1, 0, 0, 0])
})

for (const status of [401, 404]) {
  test('nor at a board that has no such route or takes a key: ' + status, async ($, on) => {
    const world = around(on, { board: status })
    await started($, world)
    await world.clock.advance(30_000)
    expect([world.opened, world.commands.length, world.asked.length]).toEqual([0, 0, 1])
  })
}

test('a board that is just stopping, or another program at its port, is one that is off', async ($, on) => {
  const world = around(on, { board: 503 })
  await started($, world)
  world.board = {}
  await world.clock.advance(1_100)
  expect(world.opened).toBe(1)
  let ui = await $.ui.mount({ ...PANE, surface: 'terminal' })
  expect(await ui.find({ type: 'Text', text: 'It is off' })).toBeDefined()
  await ui.unmount()
  world.board = reply()
  await world.clock.advance(5_100)
  ui = await $.ui.mount({ ...PANE, surface: 'terminal' })
  expect(await ui.find({ type: 'Text', text: '3 питання чекають' })).toBeDefined()
})

test('with nobody to draw for, not even the program runs, until the app is there', async ($, on) => {
  const world = around(on, { surfaces: [] })
  await started($, world)
  expect(world.programs).toBe(0)
  world.surfaces = ['desktop']
  await $.session.attach({ surface: 'desktop', clientId: 'desktop:default' })
  await world.clock.advance(5)
  await world.clock.advance(5)
  expect([world.programs, world.opened]).toEqual([1, 1])
})

test('a pane that the owner has closed stays closed in the next process, and /board brings it back', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 } })
  await started($, world)
  expect([world.opened, world.commands]).toEqual([0, ['board']])
  // With the pane closed and nothing of the session on the board, one look was all.
  await world.clock.advance(60_000)
  expect(world.asked.length).toBe(1)
  expect(await $.command.run({ command: 'board', args: '' })).toEqual({})
  expect([world.opened, world.store.size]).toEqual([1, 0])
})

test('while Claude works the board is asked, and a while after that no more', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 } })
  await started($, world)
  await $.turn.start({ turnId: 't', text: 'x' })
  await world.clock.advance(5)
  expect(world.asked.length).toBe(2)
  await $.turn.complete({ turnId: 't', reason: 'answer', answer: '', durationMs: 0, isAborted: false })
  await world.clock.advance(5_000)
  // The hook puts the question up after the turn.
  world.changes(reply([OWN], 'v2'))
  await world.clock.advance(1_100)
  expect(world.asked.at(-1)?.url).toMatch(/since=v2$/)
  world.changes(reply(ASKS, 'v3'))
  await world.clock.advance(20_000)
  const asked = world.asked.length
  await world.clock.advance(60_000)
  expect(world.asked.length).toBe(asked)
})

test('the line is back after the board was off, with the pane closed and Claude idle', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 }, board: reply([OWN]) })
  await started($, world)
  world.changes(null)
  for (let tries = 0; tries < 4; tries += 1) await world.clock.advance(5_100)
  let ui = await $.ui.mount({ ...BAND, surface: 'desktop' })
  expect(hrefs(await tree(ui))).toEqual([])
  await ui.unmount()
  world.board = reply([OWN], 'v2')
  await world.clock.advance(5_100)
  ui = await $.ui.mount({ ...BAND, surface: 'desktop' })
  expect(hrefs(await tree(ui))).toEqual(['http://localhost:18235/open#a:own'])
})

test('a subagent that works alone counts as well', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 } })
  await started($, world)
  await $.turn.start({ turnId: 'main', text: '' })
  await $.turn.start({ turnId: 'sub', text: '', agentId: 'a1' })
  await $.turn.complete({ turnId: 'main', reason: 'answer', answer: '', durationMs: 0, isAborted: false })
  await world.clock.advance(60_000)
  world.changes(reply([OWN], 'v2'))
  await world.clock.advance(1_100)
  expect(world.asked.at(-1)?.url).toMatch(/since=v2$/)
})

test('behind the tab of another pane nothing is asked, and in front of it again', async ($, on) => {
  const world = around(on)
  await started($, world)
  const ui = await $.ui.mount({ ...PANE, surface: 'terminal' })
  await world.clock.advance(5)
  world.isShown = false
  world.changes(reply(ASKS, 'v2'))
  await world.clock.advance(5_000)
  const asked = world.asked.length
  await world.clock.advance(60_000)
  expect(world.asked.length).toBe(asked)
  // And without a word from Claude Code that it is in front.
  world.isShown = true
  await world.clock.advance(1_100)
  expect(world.asked.length).toBe(asked + 1)
  await ui.unmount()
})

test('after /resume the pane is as that conversation had it, closed or open', async ($, on) => {
  const world = around(on, { store: { 'closed:s2': 1 } })
  await started($, world)
  await $.classic.SessionStart({ source: 'resume', session_id: 's2' })
  expect([world.opened, world.closed]).toEqual([1, 1])
  await $.classic.SessionStart({ source: 'resume', session_id: 's3' })
  expect([world.opened, world.closed]).toEqual([2, 1])
  // What was closed in one of them says nothing of the other.
  await $.classic.SessionStart({ source: 'clear', session_id: 's4' })
  expect([...world.store.keys()]).toEqual(['closed:s2'])
})

test('the start and the app at one moment ask the program once', async ($, on) => {
  const world = around(on)
  await $.session.start({ surface: 'terminal', isInteractive: true, cwd: '/work' })
  await $.session.attach({ surface: 'desktop', clientId: 'desktop:default' })
  await world.clock.advance(1_100)
  expect([world.programs, world.opened]).toEqual([1, 1])
})

test('an app that comes while the start still looks for one is not missed', async ($, on) => {
  const world = around(on, { surfaces: [], slow: 1_000 })
  await $.session.start({ surface: null, isInteractive: false, cwd: '/work' })
  await world.clock.advance(5)
  world.surfaces = ['desktop']
  await $.session.attach({ surface: 'desktop', clientId: 'desktop:default' })
  for (let n = 0; n < 5; n += 1) await world.clock.advance(1_000)
  expect([world.programs, world.opened]).toEqual([1, 1])
})

test('a conversation that begins while the board is off has no question of the one before', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 }, board: reply([OWN]) })
  await started($, world)
  world.changes(null)
  for (let tries = 0; tries < 3; tries += 1) await world.clock.advance(5_100)
  await $.classic.SessionStart({ source: 'clear', session_id: 's2' })
  for (let tries = 0; tries < 3; tries += 1) await world.clock.advance(5_100)
  const asked = world.asked.length
  await world.clock.advance(60_000)
  expect(world.asked.length).toBe(asked)
})

const said = (id: string, text: string) => ({ ...AT, surface: 'desktop', component: 'AssistantMessage', requestId: id, props: { text, isFirstOfReply: true } }) as const
const dialog = (component: 'ToolUse' | 'ToolResult', id: string, question: string) =>
  ({ ...AT, surface: 'desktop', component, requestId: id, props: { tool_use_id: id, tool: 'AskUserQuestion', input: { questions: [{ question }] }, output: {}, isRunning: false, isErrored: false, isInterrupted: false } }) as const
const asked = (id: string, question: string, place: string, at: number) => ({ id, title: id, question, asked: { in: place, at: new Date(at).toISOString() } })
async function ends($, id: string, text: string) {
  await $.classic.Stop({ stop_hook_active: false, last_assistant_message: text })
  await $.turn.complete({ turnId: id, reason: 'answer', answer: text, durationMs: 0, isAborted: false })
}
/** One turn whose last message this is, with what is on the board after it. */
async function answers($, world, id: string, text: string, asks: object[]) {
  await $.turn.start({ turnId: id, text: '' })
  await $.ui.render(said(id, text))
  await ends($, id, text)
  world.changes(reply(asks as typeof ASKS, id))
  await world.clock.advance(1_100)
}
const linkAt = async ($, what) => hrefs(JSON.stringify(await $.ui.render(what)))

test('a question at the end of a message has a link there, which stays when it is answered and in the next process', async ($, on) => {
  const world = around(on, { store: { 'closed:s1': 1 } })
  await started($, world)
  const now = world.clock.now()
  await answers($, world, 'm1', 'Hard or **soft**?', [asked('a:claude-1', 'Hard or soft?', 'message', now + 1)])
  expect(await linkAt($, said('m1', 'Hard or **soft**?'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  // Claude Code draws the message as ever, above it.
  expect((await $.ui.render(said('m1', 'x'))).children[0]).toMatchObject({ type: 'engine' })
  await answers($, world, 'm2', 'Good.', [])
  expect(await linkAt($, said('m1', 'Hard or **soft**?'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  expect(await $.ui.render(said('m2', 'Good.'))).toMatchObject({ type: 'engine' })
  expect(world.store.get('links:s1').links).toEqual([['m1', 'a:claude-1']])
})

test('the links of an earlier process are there again, also with the board off, and go with /clear', async ($, on) => {
  const world = around(on, { store: { 'links:s1': { at: 1, links: [['m1', 'a:claude-1']] } }, board: null })
  await started($, world)
  expect(await linkAt($, said('m1', 'Hard?'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  await $.classic.SessionStart({ source: 'fork', session_id: 's2' })
  expect(await linkAt($, said('m1', 'Hard?'))).toHaveLength(1)
  // The next process of the fork has them too.
  expect(world.store.get('links:s2').links).toEqual([['m1', 'a:claude-1']])
  await $.classic.SessionStart({ source: 'clear', session_id: 's3' })
  expect(await linkAt($, said('m1', 'Hard?'))).toEqual([])
  await $.classic.SessionStart({ source: 'resume', session_id: 's1' })
  expect(await linkAt($, said('m1', 'Hard?'))).toHaveLength(1)
})

test('no message gets a link that is not its own', async ($, on) => {
  const world = around(on)
  await started($, world)
  const now = world.clock.now()
  // One from before this turn, and one that Claude has pushed itself and names in its text.
  const old = asked('a:claude-0', 'An older one?', 'message', now - 60_000)
  await answers($, world, 'm1', 'Done.', [old, OWN])
  expect(await $.ui.render(said('m1', 'Done.'))).toMatchObject({ type: 'engine' })
  // Claude comes back to it.
  await answers($, world, 'm2', 'Still open: An older one?', [old])
  expect(await linkAt($, said('m2', ''))).toEqual(['http://localhost:18235/open#a:claude-0'])
  // An old message that is only now scrolled into view isn't the end of this turn.
  await $.turn.start({ turnId: 't3', text: '' })
  await ends($, 't3', 'Which?')
  await $.ui.render(said('m0', 'Something old'))
  world.changes(reply([asked('a:claude-3', 'Which?', 'message', now + 60_000)] as typeof ASKS, 'v3'))
  await world.clock.advance(1_100)
  expect(await $.ui.render(said('m0', 'Something old'))).toMatchObject({ type: 'engine' })
  expect(await linkAt($, said('m2', ''))).toEqual(['http://localhost:18235/open#a:claude-0'])
  // The message is drawn after the board has answered.
  await $.ui.render(said('m3', 'Which?'))
  await world.clock.advance(5)
  expect(await linkAt($, said('m3', 'Which?'))).toEqual(['http://localhost:18235/open#a:claude-3'])
})

test('a question that takes the place of another one takes the link as well', async ($, on) => {
  const world = around(on)
  await started($, world)
  const text = 'Still open: Which colour? And which size?'
  const old = asked('a:claude-1', 'Which colour?', 'message', world.clock.now() - 60_000)
  await answers($, world, 'm1', text, [old])
  expect(await linkAt($, said('m1', text))).toEqual(['http://localhost:18235/open#a:claude-1'])
  world.changes(reply([asked('a:claude-2', 'And which size?', 'message', world.clock.now() + 1)] as typeof ASKS, 'v9'))
  await world.clock.advance(1_100)
  expect(await linkAt($, said('m1', text))).toEqual(['http://localhost:18235/open#a:claude-2'])
  // Not the other way round.
  world.changes(reply([old] as typeof ASKS, 'v10'))
  await world.clock.advance(1_100)
  expect(await linkAt($, said('m1', text))).toEqual(['http://localhost:18235/open#a:claude-2'])
})

test('a question that comes to the board when the next turn is over already stands at its own message', async ($, on) => {
  const world = around(on)
  await started($, world)
  await answers($, world, 'm1', 'Which size?', [])
  await answers($, world, 'm2', 'The task is done.', [])
  world.changes(reply([asked('a:claude-1', 'Which size?', 'message', world.clock.now() + 1)] as typeof ASKS, 'v9'))
  await world.clock.advance(1_100)
  expect(await linkAt($, said('m1', 'Which size?'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  expect(await $.ui.render(said('m2', 'The task is done.'))).toMatchObject({ type: 'engine' })
})

test('a question that stands only in the box of the app is linked at the last message, and never at a later one', async ($, on) => {
  const world = around(on)
  await started($, world)
  const boxed = (id: string) => asked(id, 'Shall I merge?', 'message', world.clock.now() + 1)
  await answers($, world, 'm1', 'All is green.', [boxed('a:claude-1')])
  expect(await linkAt($, said('m1', 'All is green.'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  // Another one in its place, of which nobody knows that it belongs there, leaves the link as it is.
  world.changes(reply([boxed('a:claude-9')] as typeof ASKS, 'v7'))
  await world.clock.advance(1_100)
  expect(await linkAt($, said('m1', ''))).toEqual(['http://localhost:18235/open#a:claude-1'])
  // A turn can end once more with the same message, and with another question in the box.
  await $.turn.start({ turnId: 'm5', text: '' })
  await $.ui.render(said('m5', 'Both are ready.'))
  for (const id of ['a:claude-5', 'a:claude-6']) {
    await ends($, 'm5', 'Both are ready.')
    world.changes(reply([boxed(id)] as typeof ASKS, id))
    await world.clock.advance(1_100)
    expect(await linkAt($, said('m5', 'Both are ready.'))).toEqual(['http://localhost:18235/open#' + id])
  }
  // The next turn's message has the same words as the one before, which asked nothing, and isn't drawn yet.
  await answers($, world, 'm7', 'Ready again.', [])
  await $.turn.start({ turnId: 'm8', text: '' })
  await ends($, 'm8', 'Ready again.')
  world.changes(reply([boxed('a:claude-8')] as typeof ASKS, 'v6'))
  await world.clock.advance(1_100)
  await $.ui.render(said('m8', 'Ready again.'))
  await world.clock.advance(5)
  expect(await $.ui.render(said('m7', ''))).toMatchObject({ type: 'engine' })
  expect(await linkAt($, said('m8', 'Ready again.'))).toEqual(['http://localhost:18235/open#a:claude-8'])
  // This one comes when the next turn has begun.
  await answers($, world, 'm2', 'Ready.', [])
  await $.turn.start({ turnId: 'm3', text: '' })
  world.changes(reply([boxed('a:claude-2')] as typeof ASKS, 'v8'))
  await world.clock.advance(1_100)
  await $.ui.render(said('m3', 'The task is done.'))
  await ends($, 'm3', 'The task is done.')
  await world.clock.advance(1_100)
  expect(await linkAt($, said('m2', ''))).toEqual(['http://localhost:18235/open#a:claude-2'])
  expect(await $.ui.render(said('m3', ''))).toMatchObject({ type: 'engine' })
  // The board can be quicker than the drawing: it doesn't go to the message before.
  await $.turn.start({ turnId: 'm4', text: '' })
  await ends($, 'm4', 'Now this.')
  world.changes(reply([boxed('a:claude-4')] as typeof ASKS, 'v9'))
  await world.clock.advance(1_100)
  expect(await $.ui.render(said('m3', ''))).toMatchObject({ type: 'engine' })
  await $.ui.render(said('m4', 'Now this.'))
  await world.clock.advance(5)
  expect(await linkAt($, said('m4', 'Now this.'))).toEqual(['http://localhost:18235/open#a:claude-4'])
})

test('what is drawn follows the board by itself', async ($, on) => {
  const world = around(on, { board: reply([OWN]) })
  await started($, world)
  const pane = await $.ui.mount({ ...PANE, surface: 'terminal' })
  const band = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect([hrefs(await tree(pane)).length, hrefs(await tree(band)).length]).toEqual([2, 1])
  world.changes(reply([], 'v2'))
  await world.clock.advance(1_100)
  expect([hrefs(await tree(pane)).length, hrefs(await tree(band)).length]).toEqual([1, 0])
})

test('of two conversations that begin at one moment the last one counts', async ($, on) => {
  const world = around(on, { store: { 'links:s2': { at: 1, links: [['m1', 'a:claude-1']] }, 'closed:s2': 1 } })
  await started($, world)
  await Promise.all([
    $.classic.SessionStart({ source: 'resume', session_id: 's2' }),
    $.classic.SessionStart({ source: 'clear', session_id: 's3' }),
  ])
  await world.clock.advance(1_100)
  expect(await $.ui.render(said('m1', 'Hard?'))).toMatchObject({ type: 'engine' })
  expect([world.closed, world.store.has('closed:s3')]).toEqual([0, false])
})

test('what is kept of a conversation is kept under its own name, however slow the store is', async ($, on) => {
  const links = { at: 1, links: [['m1', 'a:claude-1']] }
  const world = around(on, { store: { 'closed:s1': 1, 'links:s1': links, 'closed:s4': 1 }, slowStore: 100 })
  await started($, world)
  const begins = [
    $.classic.SessionStart({ source: 'fork', session_id: 's2' }),
    $.classic.SessionStart({ source: 'clear', session_id: 's3' }),
  ]
  for (let n = 0; n < 12; n += 1) await world.clock.advance(100)
  await Promise.all(begins)
  expect(world.store.get('links:s2')?.links).toEqual(links.links)
  expect([world.store.has('links:s3'), world.store.has('closed:s3')]).toEqual([false, true])

  // The first is closed, which says nothing of the second. Wherever the first one stands when that begins.
  for (const later of [50, 150]) {
    const { closed } = world
    const first = $.classic.SessionStart({ source: 'resume', session_id: 's4' })
    await world.clock.advance(later)
    const second = $.classic.SessionStart({ source: 'resume', session_id: 's5' })
    for (let n = 0; n < 12; n += 1) await world.clock.advance(100)
    await Promise.all([first, second])
    expect(world.closed).toBe(closed)
  }
})

for (const later of [50, 150, 250]) {
  test(`a closed pane is kept under the name of its conversation, if the next one begins ${later} ms later`, async ($, on) => {
    const world = around(on, { store: { 'closed:s1': 1 }, slowStore: 100 })
    await started($, world)
    const first = $.classic.SessionStart({ source: 'clear', session_id: 's2' })
    await world.clock.advance(later)
    const second = $.classic.SessionStart({ source: 'resume', session_id: 's3' })
    for (let n = 0; n < 12; n += 1) await world.clock.advance(100)
    await Promise.all([first, second])
    expect(world.store.has('closed:s3')).toBe(false)
  })
}

test('a question in a dialog has its link at the answer', async ($, on) => {
  const world = around(on)
  await started($, world)
  await $.turn.start({ turnId: 't1', text: '' })
  await $.ui.render(dialog('ToolUse', 'call1', 'Which colour?\n(Also on the board: http://127.0.0.1:18235)'))
  world.changes(reply([asked('a:claude-1', 'Which colour?', 'dialog', 0)] as typeof ASKS, 'v2'))
  await world.clock.advance(1_100)
  expect(await linkAt($, dialog('ToolResult', 'call1', ''))).toEqual(['http://localhost:18235/open#a:claude-1'])
  expect(await $.ui.render(dialog('ToolResult', 'call2', ''))).toMatchObject({ type: 'engine' })
})

test('the link begins where the words above it begin', async ($, on) => {
  const world = around(on, { store: { 'links:s1': { at: 1, links: [['m1', 'a:claude-1'], ['call1', 'a:claude-2']] } } })
  await started($, world)
  // As it is drawn: past Claude Code's check of a drawing, which drops one with a prop that it doesn't take.
  const inset = async (what) => ((await (await $.ui.mount(what)).drawn()) as any).children[1].props.paddingLeft
  const [message, answer] = [said('m1', 'Hard?'), dialog('ToolResult', 'call1', '')]
  expect(await inset(message)).toBe(0.5)
  expect(await inset(answer)).toBe(0)
  expect(await inset({ ...message, surface: 'terminal' })).toBe(2)
  expect(await inset({ ...answer, surface: 'terminal' })).toBe(2)
})

test('of very many asks the pane lists the first, and says how many more there are', async ($, on) => {
  const many = Array.from({ length: 70 }, (_, n) => ({ id: 'a:q' + n, title: 'x'.repeat(900) }))
  const world = around(on, { board: { ...reply(many), projects: [{ name: 'A', asks: many }, { name: 'Last', asks: ASKS }] } })
  await started($, world)
  const drawn = await tree(await $.ui.mount({ ...PANE, surface: 'terminal' }))
  expect(hrefs(drawn).length).toBe(51)
  expect(drawn.includes('73 питання чекають') && drawn.includes('і ще 23')).toBe(true)
  expect(drawn.includes('Last')).toBe(false)
})

test('after /clear the asks of the new conversation count, and a closed pane stays closed', async ($, on) => {
  const old = 40 * 24 * 60 * 60 * 1_000
  const world = around(on, { store: { 'closed:s1': old, 'closed:gone': 1, 'links:gone': { at: 1, links: [] } } })
  await world.clock.set(old)
  await started($, world)
  await $.classic.SessionStart({ source: 'clear', session_id: 's2' })
  await world.clock.advance(5)
  expect(world.asked.at(-1)).toEqual({ url: 'GET http://127.0.0.1:18235/api/waiting', from: '{"session":"s2"}' })
  // And what is older than any conversation has gone from the store.
  expect([...world.store.keys()].sort()).toEqual(['closed:s1', 'closed:s2'])
})

test('where the short name is taken the command has a longer one', async ($, on) => {
  const world = around(on, { taken: true })
  await started($, world)
  expect([world.commands, world.opened]).toEqual([['keelboard-board'], 1])
  // The short one goes on to whose it is.
  expect((await $.command.run({ command: 'board', args: '' })).text).toBe('of another')
  expect(await $.command.run({ command: 'keelboard-board', args: '' })).toEqual({})
  expect(world.opened).toBe(2)
})

test('words, links and texts by themselves', () => {
  const says = (n: number) => speaker(WORDS, 'uk')('list.waitingAll', { n })
  expect([1, 2, 5, 11, 21, 22].map(says)).toEqual(['1 питання чекає', '2 питання чекають', '5 питань чекають', '11 питань чекають', '21 питання чекає', '22 питання чекають'])
  expect(speaker(WORDS, 'xx')('pane.own', { question: '{n} $& {question}' })).toBe('Waits: “{n} $& {question}”')
  expect(linkTo('http://localhost', 'q')).toBe('http://localhost/open#q')
  expect([plain(null), plain(' a\u0000\u2066\u061cb ')]).toEqual(['', 'a b'])
  expect(taken({ projects: [{ name: 'a', asks: [{ id: 'A b' }] }] })[0].asks[0]).toEqual({ id: '', title: '', who: '', question: '' })
})
