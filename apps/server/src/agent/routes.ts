import { Layer } from 'effect'
import { McpProtocol, McpServer } from 'effect/ai'

import { MCP_PATH } from './access.ts'
import { AgentToolsLive } from './handlers.ts'
import { AgentTools } from './tools.ts'

/** What an agent reads before the tools' own descriptions. */
const INSTRUCTIONS = `Joshify plays YouTube Music on the TV and the phone, which share one queue.
To play something: get_library for the person's taste, search_music for songs (all queries in one call), then play_on_tv with the songIds in order.
play_on_tv turns the TV on and makes sound in the person's home, so use it only when they asked for music now. To only prepare music, use save_playlist.`

/** The agents' tools as an MCP server, behind the agent token (`access.ts`). */
export const AgentRoutes = McpServer.layerHttp({
  name: 'Joshify',
  version: '1.0.0',
  instructions: INSTRUCTIONS,
  path: MCP_PATH,
  protocols: [
    McpProtocol.v2026_07_28,
    McpProtocol.v2025_11_25,
    McpProtocol.v2025_06_18,
  ],
  allowSessionTermination: true,
  // NOTE: the tools never change while the server runs, so there is nothing
  // to tell a listening client.
  allowSubscriptions: false,
  registrations: McpServer.toolkit(AgentTools).pipe(
    Layer.provide(AgentToolsLive),
  ),
})
