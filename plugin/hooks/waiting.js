// What the pane and the line above the message box show, without a word of Claude Code in it (ADR-0030). The texts are
// an agent's: plain text here, never markup, and the only thing of an ask that gets into an address is its id.

const ID = /^[a-z0-9][a-z0-9:-]{0,99}$/
// Control characters, and those that turn the direction of the text around.
const UNSEEN = /[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]+/g

export const plain = (text) => String(text ?? '').replace(UNSEEN, ' ').trim()

/**
 * The board's reply as it is drawn: `projects` is `[{ name, asks: [{ id, title, who, question, asked }] }]`, and `inChat`
 * has the other sessions that wait in their chats, `[{ question, who, project }]`. An older board has none of these.
 */
export function taken({ projects, inChat = [] }) {
  const ask = ({ id, title, who, question, asked }) => ({
    id: ID.test(id) ? id : '',
    title: plain(title),
    who: plain(who),
    // Only the asks of this very session have one.
    question: plain(question),
    // And this one only if it stands in the chat.
    asked,
  })
  return {
    projects: projects.map(({ name, asks }) => ({ name: plain(name), asks: asks.map(ask) })),
    inChat: inChat.map(({ question, who, project }) => ({ question: plain(question), who: plain(who), project: plain(project) })),
  }
}

/** `say('pane.own', { question })`: the words of the page (`src/page/say.js`), whose gaps are in braces. */
export function speaker(words, language) {
  const known = Object.hasOwn(words, language) ? language : 'en'
  const plural = new Intl.PluralRules(known)
  return (name, values = {}) => {
    const said = words[known][name]
    const text = typeof said === 'string' ? said : said[plural.select(values.n)]
    return text.replace(/\{(\w+)\}/g, (_, gap) => values[gap])
  }
}

/** The app draws a link to `localhost` only. The board leads on from there to 127.0.0.1, where its page keeps its settings. */
export function linkTo(board, id = '') {
  const { port } = new URL(board)
  return 'http://localhost' + (port && ':' + port) + '/open' + (id && '#' + id)
}
