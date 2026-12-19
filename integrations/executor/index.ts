import { defineApp, toolAnnotations, withApprovals } from "apps";
import { mcpRouter } from "apps/mcp";
import { always } from "apps/operations/approval";

import { joshify, url } from "./provider.js";

/*
 * Joshify's agent tools (apps/server/src/agent in the music repository) as
 * an Executor app, with the DJ skill beside them in skills/. One account is
 * linked for the app: the server has one agent token, for the TV's session.
 */
export default defineApp(
  { app: { accounts: { joshify } } },
  async ({ app, cache, signal }) => ({
    tools: withApprovals(
      await mcpRouter({
        url,
        account: app.accounts.joshify,
        headers: app.accounts.joshify.headers(),
        cache,
        signal,
      }),
      // None of today's tools delete anything; one that does will ask first.
      (tool) => (toolAnnotations(tool)?.destructiveHint === true ? always() : undefined),
    ),
  }),
);
