import { Config, Effect, Option, Path } from 'effect'
import { createHash, timingSafeEqual } from 'node:crypto'

import { keptSecret } from '../access/secret.ts'

/*
 * Who may use the agents' tools (`tools.ts`, served at `MCP_PATH`): whoever
 * brings the agent token, as `Authorization: Bearer <token>`. An agent has
 * no account to sign in with, and Executor calls from the internet, so the
 * gate (`access/gate.ts`) checks this instead of a cookie, on every
 * listener. The token opens nothing else.
 */

export const MCP_PATH = '/mcp'

/**
 * The agent token, made on first start and kept in `AGENT_TOKEN_PATH`.
 * Delete the file and restart the server to replace it.
 */
export const loadAgentToken = Effect.gen(function* () {
  const path = yield* Path.Path
  const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
  const file = yield* Config.String('AGENT_TOKEN_PATH').pipe(
    Config.withDefault(
      path.join(home, '.local', 'share', 'music', 'agent-token'),
    ),
  )
  return yield* keptSecret(file)
})

const sha256 = (text: string) => createHash('sha256').update(text).digest()

/** Whether an `Authorization` header carries the agent token. */
export const isAgent = (
  maybeAuthorization: Option.Option<string>,
  token: string,
): boolean =>
  Option.match(maybeAuthorization, {
    onNone: () => false,
    onSome: header => {
      const sent = /^Bearer +(\S+)$/i.exec(header.trim())?.[1]
      // NOTE: hashed so both sides are as long, which timingSafeEqual needs.
      return sent !== undefined && timingSafeEqual(sha256(sent), sha256(token))
    },
  })
