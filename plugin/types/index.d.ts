// What the module keeps in `$.state` of Claude Code. `claude plugin validate` asks for it.
declare module 'claude-code' {
  interface PluginState {
    keelboard: {
      /** How often what is known of the board has changed. */
      changes: number
    }
  }
}
