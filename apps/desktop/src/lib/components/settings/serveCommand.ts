/** What a person lets another MCP client do with Ranzip. */
export interface ServeOptions {
  runs: boolean;
  approvals: boolean;
  readRuns: boolean;
}

/** The command a client runs to use Ranzip. Answering approvals and reading every run exist only together with runs. */
export function serveCommand({ runs, approvals, readRuns }: ServeOptions): string {
  const flags = runs ? ["--allow-runs", ...(approvals ? ["--allow-approvals"] : []), ...(readRuns ? ["--allow-read-runs"] : [])] : [];
  return ["ranzip", "mcp", "serve", ...flags].join(" ");
}
