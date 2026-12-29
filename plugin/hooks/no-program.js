// What the pane says where there is no program, or one that is too old (ADR-0030). All other words come from the program,
// so these are here. Only the plugin that gets no program by itself comes to this (ADR-0033). It shows how to get it, and a
// button copies that: nothing here runs or fetches anything.
import { plain } from './waiting.js'

/** For the list of commands. */
export const SHOWS_IT = 'Show how to install the keelboard program'

/** `assets/icon.svg`, letter for letter: `test_directory_plugin.py` compares them. */
export const SIGN = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32" role="img" aria-label="keelboard">
  <!-- The mark of logo.svg for 16 px: a pixel there is 2 units here, and every edge lies on a whole one.
       The light border holds it on a dark background. -->
  <defs>
    <linearGradient id="amber" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#e7b15a"/>
      <stop offset="1" stop-color="#d8943a"/>
    </linearGradient>
  </defs>
  <rect width="32" height="32" rx="7" fill="#9fb6e0"/>
  <rect x="2" y="2" width="28" height="28" rx="5" fill="#22335a"/>
  <g fill="#a9c4f5">
    <rect x="6" y="6" width="4" height="4" rx="2"/>
    <rect x="12" y="6" width="14" height="4" rx="2"/>
    <rect x="6" y="22" width="4" height="4" rx="2"/>
    <rect x="12" y="22" width="10" height="4" rx="2"/>
  </g>
  <rect x="4" y="12" width="24" height="8" rx="2.5" fill="url(#amber)"/>
  <path d="M7.5,16 l2,2.2 l3.6,-4.6" fill="none" stroke="#241a0b" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
</svg>`

/**
 * `{ line, page, old, hasBoard }` is what first-start.sh has printed: `old` is the path of a program that is too old, or
 * empty. `copy` is `{ state, press }`, and `state` is `offered`, `copied` or `failed`.
 */
export function stepLeft({ line, page, old, hasBoard }, copy, { surface, props }, { Box, Text, Button, Code, Link, Svg }) {
  const text = (said, more = {}) => Text({ ...more, children: [said] })
  const small = { dimColor: true, size: 'caption' }
  const left = old ? 'a newer keelboard program' : 'install the keelboard program'
  if (props.placement === 'widget') return text(`One step is left: ${left}`)

  const run = 'un this in a terminal, then open a new session:'
  const how = hasBoard ? `You have a board already: /keelboard:settings tries a newer program on it first. Without that trial, r${run}` : `R${run}`
  const why = old ? ` ${plain(old)} is too old for this plugin, or doesn't start.` : ''
  const isInTerminal = surface === 'terminal'
  const canCopy = copy.state !== 'failed'
  // What is selected there can have the breaks in it. Without the button only the README surely has it whole.
  const isBroken = isInTerminal && !canCopy && props.bodyColumns < line.length
  const button = canCopy
    ? Box({ flexDirection: 'row', children: [Button({ key: 'copy', label: copy.state === 'copied' ? 'Copied' : 'Copy', onPress: copy.press })] })
    : // "May", as an app that doesn't answer can have copied it all the same.
      text(`It may not be copied.${isBroken ? '' : ' Select the command instead.'}`, small)
  const name = Box({ flexDirection: 'column', children: [text('keelboard', { weight: 'semibold' }), text('agents ask, you decide', small)] })
  return Box({
    flexDirection: 'column',
    rowGap: 1,
    children: [
      // A terminal draws no picture, and would have a gap there.
      isInTerminal ? name : Box({ flexDirection: 'row', alignItems: 'center', columnGap: 1, children: [Svg({ source: SIGN, alt: 'keelboard', width: 40, height: 40 }), name] }),
      text(`One step is left: ${left}.${why} ${how}`),
      // The desktop app draws a copy icon of its own at the code.
      Box({ flexDirection: 'column', rowGap: 'xs', children: [Code({ source: line, language: 'sh' }), ...(surface === 'desktop' ? [] : [button])] }),
      text('5 to 8 MB, into ~/.local/bin. Until then Claude asks in the chat only.', small),
      ...(isBroken ? [text('The command is broken up here. Behind this link it is whole:', small)] : []),
      Text({ children: [Link({ href: page, label: 'What it installs ↗' })] }),
    ],
  })
}
