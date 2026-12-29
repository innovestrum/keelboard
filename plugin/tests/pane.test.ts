// Run by `claude plugin test`: no session, no sign-in, no network. Claude Code is a stand-in here, so what the pane
// looks like and that it opens by itself is tried by hand.
import { expect, mock, test } from 'claude-code/testing'
import { register } from '../hooks/register.js'
import { linkTo, plain, speaker, taken } from '../hooks/waiting.js'

const HOSTILE = '[here](https://evil.example) **x** \u001b]8;;https://evil.example\u0007y\u202e /board'
const WORDS = {
  en: {
    'board.name': 'Board', 'list.nothingShort': 'Nothing waits', 'list.waitingAll': { one: '{n} ask waits', other: '{n} asks wait' },
    'project.none': 'Unnamed', 'list.empty': 'No open ask', 'chat.name': 'Waits in the chat', 'pane.command': 'Show it', 'pane.looking': 'Looking…', 'pane.off': 'It is off', 'pane.all': 'Whole board',
    'pane.more': 'and {n} more', 'pane.own': 'Waits: “{question}”', 'pane.owns': { one: '{n} question waits', other: '{n} questions wait' }, 'pane.open': 'Open', 'pane.link': 'On the board',
  },
  uk: {
    'board.name': 'Дошка', 'list.nothingShort': 'Нічого не чекає',
    'list.waitingAll': { one: '{n} питання чекає', few: '{n} питання чекають', many: '{n} питань чекають' },
    'project.none': 'Без назви', 'list.empty': 'Немає відкритих питань', 'chat.name': 'Чекає в чаті', 'pane.command': 'Показати', 'pane.looking': 'Дивлюся…', 'pane.off': 'Не запущена', 'pane.all': 'Уся дошка',
    'pane.more': 'і ще {n}', 'pane.own': 'Чекає: «{question}»', 'pane.owns': { one: '{n} чекає', few: '{n} чекають', many: '{n} чекають' }, 'pane.open': 'Відкрити', 'pane.link': 'На дошці',
  },
}
// What first-start.sh of the directory's plugin prints without a program.
const LINE = 'x'.repeat(71) + '|sh'
const PAGE = 'https://github.com/innovestrum/keelboard#install'
const without = (more = {}) => ({ missing: { line: LINE, page: PAGE, old: '', hasBoard: false, ...more } })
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
const PANE = { ...AT, component: 'Pane', requestId: 'keelboard', props: { title: 'keelboard', isFocused: false, bodyColumns: 40, placement: 'dock', scroll: SCROLL, view: {} } } as const
const BAND = { ...AT, component: 'AbovePrompt', requestId: 'above-prompt', props: { hasSurvey: false, isCollapsed: false, isWorking: false, maxRows: 10, bodyColumns: 100, scroll: SCROLL, view: {} } } as const

/**
 * Claude Code around the plugin. `board()` is what the board says to a request: its JSON, a status, or null for one that
 * is off. One with a version is held until `board.changes()`.
 */
function around(on, { told = TOLD as object | null, board = reply() as unknown, surfaces = ['terminal'], isShown = true, slow = 0, slowStore = 0, store = {}, taken = false } = {}) {
  const clock = mock.clock(on)
  const world = { board, id: 's1', asked: [] as { url: string, from: string }[], programs: 0, told: told as object | null, toldBoard: [] as string[], prompts: [] as object[], slowBoard: 0, opened: 0, titles: new Set<string>(), closed: 0, commands: [] as string[], slowProgram: 0, store: new Map(Object.entries(store)), clock }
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
  on('session.state', ($, e) => ({ status: e.status }))
  on('session.end', ($, e) => ({ sessionId: e.sessionId }))
  on('classic.Notification', () => ({}))
  on('process.run', async ($, e) => {
    const about = /hook (permission-\w+)$/.exec(e.argv.join(' '))
    if (about) {
      world.toldBoard.push(about[1])
      world.prompts.push(JSON.parse(e.init?.stdin ?? '{}'))
      if (world.slowBoard) await clock.sleep(world.slowBoard)
      return { value: { exitCode: 0, stdout: '', stderr: '' } }
    }
    world.programs += 1
    expect(e.argv.slice(1).join(' ')).toMatch(/run\.sh hook pane$/)
    if (world.slowProgram) await clock.sleep(world.slowProgram)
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
  on('ui.open', ($, e) => { world.opened += 1; world.titles.add(e.title); return { value: { isPlaced: true } } })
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
    // Whatever the language, so that a person sees which plugin it is.
    expect([...world.titles]).toEqual(['keelboard'])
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
  // Put up in the last moment.
  await world.clock.advance(500)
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

const PROMPT = { status: 'waiting', waitingFor: 'permission prompt' } as const
const NOTIFIED = { notification_type: 'permission_prompt', message: 'Claude needs your permission to use Bash', session_id: 's1', cwd: '/work' }
const [WAITS, OVER] = ['permission-waits', 'permission-over']

test('a permission prompt is told to the board once it has waited, and its end at once', async ($, on) => {
  // Whether there is anything to draw, or a pane at all, makes no difference.
  const world = around(on, { surfaces: [], told: null })
  await started($, world)
  // Answered before Claude Code sends the notification: no program runs, and none after any call of a tool.
  for (const status of [{ status: 'busy' }, PROMPT, { status: 'busy' }, { status: 'idle' }] as const) await $.session.state(status)
  await $.classic.Notification({ ...NOTIFIED, notification_type: 'idle_prompt' })
  await world.clock.advance(10_000)
  expect(world.toldBoard).toEqual([])
  for (let round = 0; round < 2; round += 1) {
    await $.session.state(PROMPT)
    await $.classic.Notification(NOTIFIED)
    await world.clock.advance(5)
    expect(world.toldBoard).toEqual([WAITS])
    await $.session.state({ status: 'busy' })
    await world.clock.advance(5)
    await $.session.state({ status: 'idle' })
    await world.clock.advance(5)
    expect(world.toldBoard.splice(0)).toEqual([WAITS, OVER])
  }
  const about = { hook_event_name: 'Notification', session_id: 's1', cwd: '/work', message: NOTIFIED.message }
  expect(world.prompts).toEqual([about, about, about, about])
})

test('two prompts at once are over with the last of them, and a dialog is none', async ($, on) => {
  const world = around(on)
  await started($, world)
  await $.session.state(PROMPT)
  await $.classic.Notification(NOTIFIED)
  await $.classic.Notification(NOTIFIED)
  await world.clock.advance(5)
  // One of them is answered: Claude Code still says that it waits.
  await $.session.state(PROMPT)
  await world.clock.advance(5)
  expect(world.toldBoard).toEqual([WAITS, WAITS])
  await $.session.state({ status: 'waiting', waitingFor: 'input needed' })
  await world.clock.advance(5)
  expect(world.toldBoard.splice(0)).toEqual([WAITS, WAITS, OVER])
  await $.classic.Notification({ ...NOTIFIED, message: 'Claude needs your permission to use AskUserQuestion' })
  await world.clock.advance(5)
  expect(world.toldBoard).toEqual([])
})

test('an answer that is quicker than the program on its way is told once more, and no prompt waits for it', async ($, on) => {
  const world = around(on)
  await started($, world)
  world.slowBoard = 3_000
  await $.session.state(PROMPT)
  const before = await world.clock.now()
  await $.classic.Notification(NOTIFIED)
  await world.clock.advance(5)
  await $.session.state({ status: 'busy' })
  expect(await world.clock.now()).toBe(before + 5)
  await world.clock.advance(5)
  expect(world.toldBoard).toEqual([WAITS, OVER])
  for (let n = 0; n < 4; n += 1) await world.clock.advance(3_000)
  expect(world.toldBoard).toEqual([WAITS, OVER, OVER])
})

test('a session that ends takes its line along', async ($, on) => {
  const world = around(on)
  await started($, world)
  await $.session.end({ reason: 'other', sessionId: 's1', resume: { id: 's1' } })
  expect(world.toldBoard).toEqual([])
  await $.session.state(PROMPT)
  await $.classic.Notification(NOTIFIED)
  await world.clock.advance(5)
  await $.session.end({ reason: 'other', sessionId: 's1', resume: { id: 's1' } })
  expect(world.toldBoard).toEqual([WAITS, OVER])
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

const dialog = (component: 'ToolUse' | 'ToolResult', id: string, question: string) =>
  ({ ...AT, surface: 'desktop', component, requestId: id, props: { tool_use_id: id, tool: 'AskUserQuestion', input: { questions: [{ question }] }, output: {}, isRunning: false, isErrored: false, isInterrupted: false } }) as const
const asked = (id: string, question: string, place: string) => ({ id, title: id, question, asked: { in: place, at: '2026-12-29T10:00:00Z' } })
const linkAt = async ($, what) => hrefs(JSON.stringify(await $.ui.render(what)))

test('the links of an earlier process are there again, also with the board off, and go with /clear', async ($, on) => {
  const world = around(on, { store: { 'links:s1': { at: 1, links: [['m1', 'a:claude-1']] } }, board: null })
  await started($, world)
  expect(await linkAt($, dialog('ToolResult', 'm1', 'Hard?'))).toEqual(['http://localhost:18235/open#a:claude-1'])
  await $.classic.SessionStart({ source: 'fork', session_id: 's2' })
  expect(await linkAt($, dialog('ToolResult', 'm1', 'Hard?'))).toHaveLength(1)
  // The next process of the fork has them too.
  expect(world.store.get('links:s2').links).toEqual([['m1', 'a:claude-1']])
  await $.classic.SessionStart({ source: 'clear', session_id: 's3' })
  expect(await linkAt($, dialog('ToolResult', 'm1', 'Hard?'))).toEqual([])
  await $.classic.SessionStart({ source: 'resume', session_id: 's1' })
  expect(await linkAt($, dialog('ToolResult', 'm1', 'Hard?'))).toHaveLength(1)
})

test('sessions that wait in their chats stand below the asks, as plain text, and count as none', async ($, on) => {
  const inChat = [{ question: HOSTILE, who: 'Design', project: 'Перший' }, { question: 'Have you signed in?', who: null, project: 'cafe' }]
  const world = around(on, { board: { ...reply([OWN]), inChat } })
  await started($, world)
  const pane = await $.ui.mount({ ...PANE, surface: 'terminal' })
  const drawn = await tree(pane)
  expect(await pane.find({ type: 'Text', text: '1 питання чекає' })).toBeDefined()
  expect(drawn.indexOf('Чекає в чаті')).toBeGreaterThan(drawn.indexOf('Cover'))
  expect(drawn.includes('Перший · Design') && drawn.includes('Have you signed in?')).toBe(true)
  expect(hrefs(drawn)).toEqual(['http://localhost:18235/open', 'http://localhost:18235/open#a:own'])
  expect(drawn.includes('\\u001b') || drawn.includes('\u202e')).toBe(false)
  world.changes({ ...reply([], 'v2'), inChat })
  await world.clock.advance(1_100)
  expect(await pane.find({ type: 'Text', text: 'Немає відкритих питань' })).toBeDefined()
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
  expect(await $.ui.render(dialog('ToolResult', 'm1', 'Hard?'))).toMatchObject({ type: 'engine' })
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
  world.changes(reply([asked('a:claude-1', 'Which colour?', 'dialog')] as typeof ASKS, 'v2'))
  await world.clock.advance(1_100)
  expect(await linkAt($, dialog('ToolResult', 'call1', ''))).toEqual(['http://localhost:18235/open#a:claude-1'])
  expect(await $.ui.render(dialog('ToolResult', 'call2', ''))).toMatchObject({ type: 'engine' })
})

test('the link begins where the words above it begin', async ($, on) => {
  const world = around(on, { store: { 'links:s1': { at: 1, links: [['call1', 'a:claude-2']] } } })
  await started($, world)
  // As it is drawn: past Claude Code's check of a drawing, which drops one with a prop that it doesn't take.
  const inset = async (what) => ((await (await $.ui.mount(what)).drawn()) as any).children[1].props.paddingLeft
  const answer = dialog('ToolResult', 'call1', '')
  expect(await inset(answer)).toBe(0)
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

for (const surface of ['terminal', 'desktop', 'vscode'] as const) {
  test('without a program the pane says how to get it, and does nothing else: ' + surface, async ($, on) => {
    const world = around(on, { told: without() })
    await started($, world)
    await $.turn.start({ turnId: 't', text: '' })
    await world.clock.advance(60_000)
    expect([world.programs, world.opened, world.commands, world.asked.length]).toEqual([1, 1, ['board'], 0])
    expect([...world.titles]).toEqual(['keelboard'])
    const ui = await $.ui.mount({ ...PANE, surface })
    const drawn = await tree(ui)
    expect(await ui.find({ type: 'Text', text: 'One step is left: install the keelboard program. Run this in a terminal, then open a new session:' })).toBeDefined()
    expect(((await ui.find({ type: 'Code' })) as any).props.source).toBe(LINE)
    expect(hrefs(drawn)).toEqual([PAGE])
    // A picture, and no gap where none can be drawn. With the button nobody has to copy a command that is broken up.
    expect([drawn.includes('"Svg"'), drawn.includes('broken up here')]).toEqual([surface !== 'terminal', false])
    await ui.unmount()
    const small = await $.ui.mount({ ...PANE, surface, props: { ...PANE.props, placement: 'widget' } })
    expect(await small.find({ type: 'Text', text: 'One step is left: install the keelboard program' })).toBeDefined()
    expect(await small.find({ type: 'Code' })).toBeUndefined()
  })
}

test('the desktop app has a copy icon at the code, so there is no button of ours, whatever came of one elsewhere', async ($, on) => {
  const world = around(on, { told: without() })
  on('ui.copy', () => ({ deny: 'no' }))
  await started($, world)
  const terminal = await $.ui.mount({ ...PANE, surface: 'terminal' })
  const app = await $.ui.mount({ ...PANE, surface: 'desktop' })
  expect([await app.find({ type: 'Button' }), Boolean(await terminal.find({ key: 'copy' }))]).toEqual([undefined, true])
  await terminal.press({ key: 'copy' })
  expect((await tree(terminal)).includes('It may not be copied.')).toBe(true)
  expect((await tree(app)).includes('copied')).toBe(false)
  expect(((await app.find({ type: 'Code' })) as any).props.source).toBe(LINE)
})

for (const surface of ['terminal', 'vscode'] as const) {
  test('the button copies the command and nothing else, and says so for a moment: ' + surface, async ($, on) => {
    const world = around(on, { told: without() })
    const copied: unknown[] = []
    on('ui.copy', ($, e) => { copied.push([e.text, e.surface]); return { value: { isCopied: true } } })
    await started($, world)
    const ui = await $.ui.mount({ ...PANE, surface })
    const label = async () => ((await ui.find({ key: 'copy' })) as any)?.props.label
    expect([await label(), copied.length]).toEqual(['Copy', 0])
    await ui.press({ key: 'copy' })
    expect(copied).toEqual([[LINE, surface]])
    expect(await label()).toBe('Copied')
    // Pressed again, it says so for as long again.
    await world.clock.advance(1_500)
    await ui.press({ key: 'copy' })
    await world.clock.advance(1_500)
    expect(await label()).toBe('Copied')
    await world.clock.advance(600)
    expect(await label()).toBe('Copy')
    expect([world.programs, world.asked.length]).toEqual([1, 0])
  })

  const failures = { 'an app without a clipboard': { value: { isCopied: false, reason: 'no-clipboard' } }, 'no answer': { value: { isCopied: false, reason: 'unanswered' } }, 'a refusal': { deny: 'no' } } as const
  for (const [what, answer] of Object.entries(failures)) {
    test(`where it isn't copied, that is said and the command stays: ${what}, ${surface}`, async ($, on) => {
      const world = around(on, { told: without() })
      on('ui.copy', () => answer)
      await started($, world)
      const ui = await $.ui.mount({ ...PANE, surface })
      await ui.press({ key: 'copy' })
      const drawn = await tree(ui)
      expect([drawn.includes('It may not be copied.'), drawn.includes('Copied'), await ui.find({ key: 'copy' })]).toEqual([true, false, undefined])
      expect(((await ui.find({ type: 'Code' })) as any).props.source).toBe(LINE)
      // In a narrow terminal selecting it doesn't help either.
      const isBroken = surface === 'terminal'
      expect([drawn.includes('broken up here'), drawn.includes('Select the command')]).toEqual([isBroken, !isBroken])
      await ui.unmount()
      const wide = await tree(await $.ui.mount({ ...PANE, surface, props: { ...PANE.props, bodyColumns: 100, placement: 'inline' } }))
      expect([wide.includes('broken up here'), wide.includes('Select the command')]).toEqual([false, true])
    })
  }
}

test('one that is too old is named, as plain text, and a board in use leads to the settings first', async ($, on) => {
  const world = around(on, { told: without({ old: '/home/\u202e\u001b[1m**x**/keelboard', hasBoard: true }) })
  await started($, world)
  const drawn = await tree(await $.ui.mount({ ...PANE, surface: 'desktop' }))
  expect(drawn.includes('**x**/keelboard is too old for this plugin') && drawn.includes('/keelboard:settings tries a newer program on it first')).toBe(true)
  expect(drawn.includes('\\u001b') || drawn.includes('\u202e') || drawn.includes('"Markdown"')).toBe(false)
})

// The kit has no event for a pane that a person closes, so the hooks are called here as Claude Code would.
test('closed by the owner, the step never comes back by itself, and /board shows it. Without a call that copies the button only goes', async () => {
  const hooks: Record<string, (...args: unknown[]) => Promise<unknown>> = {}
  // Of several for one event the last, which for `ui.render` is that of the pane.
  register((name, ...rest) => { hooks[name] = rest.at(-1) })
  const store = new Map()
  const later: (() => Promise<void>)[] = []
  let opened = 0
  const $ = {
    clock: { after: (_, run) => later.push(run) },
    session: { surfaces: async () => ['desktop'], id: async () => 's1' },
    plugin: { root: '' },
    process: { hookEnv: async () => ({}), run: async () => ({ stdout: JSON.stringify(without()) }) },
    store: { get: async (key) => store.get(key), set: async (key, value) => { store.set(key, value) }, delete: async (key) => { store.delete(key) } },
    // No `$.ui.copy`: 2.1.335 has it, the oldest that the plugin is for.
    ui: { open: async () => { opened += 1 }, resolve: () => new Proxy({}, { get: (_, type) => (props) => ({ type, props }) }) },
    state: { get: async () => 0, set: async () => {} },
    command: { register: async () => ({}) },
  }
  const next = async () => ({})
  await hooks['session.start']($, {}, next)
  for (const run of later) await run()
  let press = async (_: object) => {}
  const buttonIn = (one) => (one?.type === 'Button' ? one : [one?.props?.children].flat().filter(Boolean).map(buttonIn).find(Boolean))
  const drawn = async () => {
    const all = await hooks['ui.render']($, { ...PANE, surface: 'terminal' }, next)
    press = buttonIn(all)?.props.onPress
    return JSON.stringify(all)
  }
  expect((await drawn()).includes('"label":"Copy"')).toBe(true)
  await press({ surface: 'terminal' })
  const after = await drawn()
  expect([after.includes(LINE), after.includes('It may not be copied.'), after.includes('Copied'), press]).toEqual([true, true, false, undefined])
  // The window has closed, or another plugin did it.
  await hooks['ui.close']($, { id: 'keelboard', origin: { kind: 'unload' } }, next)
  expect([opened, store.size]).toEqual([1, 0])
  await hooks['ui.close']($, { id: 'keelboard', origin: { kind: 'person' } }, next)
  expect([...store]).toEqual([['no-program:closed', true]])
  await hooks['command.run']($, { command: 'board' }, next)
  expect([opened, store.size]).toEqual([2, 1])
})

test('nor in the next session, long after, and what goes from the store with the time leaves that there', async ($, on) => {
  const world = around(on, { told: without(), store: { 'no-program:closed': true, 'closed:s1': 1 } })
  await world.clock.set(400 * 24 * 60 * 60 * 1_000)
  await started($, world)
  expect([world.opened, world.commands]).toEqual([0, ['board']])
  // The program has come. The pane with the board was never closed in this conversation.
  world.told = TOLD
  await $.classic.SessionStart({ source: 'clear', session_id: 's2' })
  for (let n = 0; n < 3; n += 1) await world.clock.advance(1_100)
  expect([world.opened, world.programs]).toEqual([1, 2])
  // The time goes over the store at the next thing that is kept.
  world.store.set('closed:s2', 1)
  await $.classic.SessionStart({ source: 'resume', session_id: 's2' })
  await $.classic.SessionStart({ source: 'clear', session_id: 's3' })
  expect([...world.store.keys()].sort()).toEqual(['closed:s3', 'no-program:closed'])
})

test('once the program has come, the next start in the same window has the board in its place', async ($, on) => {
  const world = around(on, { told: without() })
  await started($, world)
  // Claude Code draws a pane again only if what it was drawn from has changed.
  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  expect(await ui.find({ type: 'Code' })).toBeDefined()
  // Not yet: nothing is opened a second time.
  await $.classic.SessionStart({ source: 'clear', session_id: 's2' })
  await world.clock.advance(1_100)
  expect([world.opened, world.closed, world.asked.length]).toEqual([1, 0, 0])
  world.told = TOLD
  await $.classic.SessionStart({ source: 'clear', session_id: 's3' })
  for (let n = 0; n < 3; n += 1) await world.clock.advance(1_100)
  expect([world.opened, world.closed]).toEqual([2, 1])
  expect(world.asked[0]).toEqual({ url: 'GET http://127.0.0.1:18235/api/waiting', from: '{"session":"s3"}' })
  expect(await ui.find({ type: 'Text', text: '3 питання чекають' })).toBeDefined()
  expect(await ui.find({ type: 'Code' })).toBeUndefined()
})

test('two starts while the program is still being asked leave the board in its place', async ($, on) => {
  const world = around(on, { told: without() })
  await started($, world)
  Object.assign(world, { told: TOLD, slowProgram: 3_000 })
  await $.classic.SessionStart({ source: 'clear', session_id: 's2' })
  // The second answer comes once the first has the board drawn.
  for (let n = 0; n < 4; n += 1) await world.clock.advance(500)
  await $.classic.SessionStart({ source: 'clear', session_id: 's3' })
  for (let n = 0; n < 10; n += 1) await world.clock.advance(500)
  expect([world.programs, world.opened, world.closed]).toEqual([3, 2, 1])
})

test('a program that goes away while its board is off leaves the pane as it is', async ($, on) => {
  const world = around(on, { board: null })
  await started($, world)
  await world.clock.advance(5_100)
  world.told = without()
  await $.command.run({ command: 'board', args: '' })
  await world.clock.advance(5_100)
  const ui = await $.ui.mount({ ...PANE, surface: 'terminal' })
  expect(await ui.find({ type: 'Text', text: 'It is off' })).toBeDefined()
})

test('words, links and texts by themselves', () => {
  const says = (n: number) => speaker(WORDS, 'uk')('list.waitingAll', { n })
  expect([1, 2, 5, 11, 21, 22].map(says)).toEqual(['1 питання чекає', '2 питання чекають', '5 питань чекають', '11 питань чекають', '21 питання чекає', '22 питання чекають'])
  expect(speaker(WORDS, 'xx')('pane.own', { question: '{n} $& {question}' })).toBe('Waits: “{n} $& {question}”')
  expect(linkTo('http://localhost', 'q')).toBe('http://localhost/open#q')
  expect([plain(null), plain(' a\u0000\u2066\u061cb ')]).toEqual(['', 'a b'])
  expect(taken({ projects: [{ name: 'a', asks: [{ id: 'A b' }] }] }).projects[0].asks[0]).toEqual({ id: '', title: '', who: '', question: '' })
})
