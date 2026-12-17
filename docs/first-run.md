# Check a scene before drafting

Suppose a character confronts a witness in chapter three. The scene only works if the character already knows where to find them. Build that dependency into the story before asking for prose.

## Try a scene in the browser

The WebAssembly terminal opens in Draft. It shares the Rust manuscript tree, prose reader and key handling with the desktop app. Start with two short scenes and try the following.

1. Press `j` or `k` to select a scene. Press `e` to edit its prose. Save the change in the editor.
2. Press `c` to compare the latest edit with the preceding text. Press `c` again to return. The browser keeps one previous edit per scene. Press `u` to switch between the two.
3. Press `x` to see the word count and sentence lengths. Dialogue contributes to the word count. The sentence statistics cover narration. Press `x` again to return.
4. Press `1gt` for World, `2gt` for Plot or `3gt` for Draft. Press `?` for browser shortcuts. Use `/` and Enter to search the current pane, then `n` for the next match.

The browser works on a manuscript copy. It shows one event per scene in Plot and a limited set of fields in World. Export your changes before closing the tab. Keep the original story file for its history, relationships and plans. Use the desktop app for continuity checks, model runs, proposal review and MCP access.

## Create a working book

```sh
storypnt new mybook
storypnt mybook.storypnt
```

Use the [viewer keys](keys.md) to explore the book. Add the witness and protagonist, the scene where the address is learned, and the later confrontation. Give each event a place in the plot. Keep the address out of the protagonist's knowledge until the discovery.

## Review the plan

```sh
storypnt check mybook.storypnt
storypnt plan mybook.storypnt
```

Review the reported issues and the proposed drafting work. If the confrontation comes first, move the discovery or change the point of view. Read the scene outline yourself. A consistency check cannot decide what makes a reveal convincing.

## Keep your own draft

Choose a [model](models.md) only if you want drafting help. Check the plan and expected cost before requesting generation. Use [writing and revision](writing.md) for the handoff to your editor and [trust](trust.md) before sharing a manuscript with a remote endpoint.
