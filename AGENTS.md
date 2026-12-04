# Agent Instructions for rkllm-shell

## Git Workflow Requirements

### Branch Strategy
- **Always create a new branch** for each specific feature or bugfix
- Branch naming convention: `feature/<description>` or `fix/<description>` or `chore/<description>`
- Do NOT commit directly to `main` or `docs/user-guide` unless it's a direct continuation of planned work on that branch
- Example: `git checkout -b fix/qwen-chat-template`

### Commit Requirements
- **Every commit must be detailed and descriptive**
- Commit message format:
  ```
  <type>: <short summary>

  <detailed description of what was changed and why>

  Files changed:
  - file1.rs: description
  - file2.rs: description
  ```
- Types: `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `style`
- Include the reasoning behind changes, not just what changed
- Reference any related issues or feedback

### Example Commit Message
```
fix: resolve Qwen chat template override and quit command server shutdown

- Remove rkllm_set_chat_template() call that disabled Qwen's native ChatML
  template handling (including enable_thinking)
- Use ChatML format (\u{3000}{role}\u{3001}) for Qwen models instead of
  generic <|System|>/<|User|>/<|Assistant|> markers
- Fix quit command to keep server running in background after shell exits
  by forgetting the JoinHandle (std::mem::forget) to prevent tokio from
  aborting the server task
- Stop command still gracefully shuts down the server

Files changed:
- rkllm-shell/src/rkllm_runtime.rs: Removed rkllm_set_chat_template() call
- rkllm-shell/src/server/apis/chat.rs: Added ChatML formatting for Qwen
- rkllm-shell/src/server/apis/generate.rs: Added ChatML formatting for Qwen
- rkllm-shell/src/args.rs: Detach server handle on quit
- rkllm-shell/src/commands/mod.rs: Quit doesn't initiate shutdown
```

### PR Process
1. Create feature/fix branch from `main`
2. Implement changes with detailed commits
3. Push branch to origin
4. Open a Pull Request against `main`
5. Do not merge directly to `main` without review