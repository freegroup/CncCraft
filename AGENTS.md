# CncCraft agent instructions

Read `README.md` for project context and `BUILD.md` when working on builds or packaging.

<!-- codebase-memory-mcp:start -->
## Codebase Memory

For structural codebase exploration, use the installed `codebase-memory` skill
and the `codebase-memory-mcp` MCP server (configured globally for Codex and Claude Code).

- At session start or after compaction, call `list_projects` and select the project
  whose `root_path` matches this repository. Pass its returned `name`, or the
  absolute repository root, as `project`; do not assume the folder name is the key.
- Call `index_status` before structural exploration. If the project has no index,
  call `index_repository` with this repository's absolute path as `repo_path`.
  For asynchronous indexing, poll the same path with `status: true` until it succeeds.
- Use Tier 2 verification by default: `search_graph` to discover symbols,
  `trace_path` for callers and callees, and `get_code_snippet` for exact source.
  Follow pagination for conclusions that require complete results.
- Call `check_index_coverage` for every file relied on; include relevant scopes
  for negative or exhaustive claims. Read reported missed lines directly and
  qualify conclusions when coverage is incomplete, stale, pending, or unknown.
- Use `rg` and file reads for literals, configuration, documentation, and coverage
  fallback. If MCP is unavailable, use source reads and state that limitation.
- Automatic graph refresh requires `auto_watch` and an active MCP session
  watching this root. Check freshness rather than assuming the graph is current.
<!-- codebase-memory-mcp:end -->
