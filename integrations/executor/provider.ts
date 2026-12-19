import { bearer, defineProvider, object, secrets, string } from "apps";
import { mcpHealth } from "apps/mcp";

/** The app's public address (README "Public address"), and its agents' tools. */
const HOST = "joshify.tail76a394.ts.net";
export const url = `https://${HOST}/mcp`;

export const joshify = defineProvider({
  name: "Joshify",
  hosts: [HOST],
  auth: {
    token: secrets({
      label: "Agent token",
      fields: object({
        token: string({
          minLength: 32,
          title: "Agent token",
          description:
            "On the machine that runs the music server, run `cat ~/.local/share/music/agent-token` and paste the line it prints.",
        }),
      }),
      request: ({ token }) => bearer(token),
    }),
  },
  health: (check) => mcpHealth(check, { url, headers: check.account.headers() }),
});
