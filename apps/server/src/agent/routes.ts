import { Layer } from 'effect'
import { McpProtocol, McpServer } from 'effect/ai'

import { MCP_PATH } from './access.ts'
import { AgentToolsLive } from './handlers.ts'
import { AgentTools } from './tools.ts'

/** What an agent reads before the tools' own descriptions. */
const INSTRUCTIONS = `Joshify plays YouTube Music on the TV and the phone, which share one queue.
To play songs the person named: play_on_tv with "songs", each "title artist". That one call is enough.
To choose songs for them: get_library for their taste, search_music (all queries in one call), then play_on_tv with the songIds in order.
The TV shows each song's own visuals, with its lyrics at the hook and the big moments. To shape them, get_song_map and plan_visuals before playing. Don't keep the person waiting for it: when they want music now, play first, and plan the songs that come after.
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
