# Changelog

All notable changes to storypnt are documented in this file.
This project follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `export --format pdf` writes the book for print, set by typst, which
  you install: at 5 × 8, 5.25 × 8, 5.5 × 8.5, 6 × 9 in, A5 or B-format,
  named as `pdf:6x9`, in Libertinus Serif, embedded. Without typst,
  storypnt says so and makes nothing; `--format typst` writes the Typst
  source to set elsewhere. The PDF is not PDF/X, which typst cannot make.

- `history` lists every change and every move through the history,
  newest first, as a tool, a command and the viewer's `:history`: who
  made each and when, and for a move such as a revert, which way it went,
  over how many changes, and why. An agent without the content power is
  told numbers, times and which kind of actor, and no labels or messages.
- An agent is not told the name of a scene that goes only to your own
  model, or of the events it tells, by any answer: it reads
  `[kept from agents]`. `list` does not find such a scene by its words,
  `list_proposals` leaves out changes to it whenever they were asked
  for, and a task on your own model that fails on it says only that.
- The command line records who acted: `cli:terminal` when a terminal is
  on standard input, `cli:script` otherwise; the viewer records `tui`.
  At a terminal you are the author, so prose `save-prose` keeps is
  current. A script is held as an agent is: its prose waits in Review
  and `revert` will not take back your changes. `save-prose` and
  `task submit` take `--from FILE` in place of `-` on standard input.
- `storypnt plan --json` and `storypnt run --json` leave out fields that
  hold nothing, as the `plan` and `run` tools always have, so both faces
  give the same object. A run's chapter, part or scene may be named by
  its id on the command line as well as by its name.
- A long context prepared for an agent's own model pages by `cursor` and
  `next_cursor`, as every long answer does, in place of `context_part`.
  A task's answer is held to minimum lengths, and each change it asks for
  to one of the forms `add_proposal` takes, as are `add_proposal`'s own.
- An agent program is no longer given `XDG_RUNTIME_DIR`, nor a proxy
  whose address carries a user and password. An agent that started a run
  is told how a step ended without what the program's own tools did.
- A run an agent starts with a step on a model that has no price needs
  `--budget-tokens`: a budget in dollars cannot hold that step. What a
  run spent is counted against the connection from the story's own
  record of it, even when the run ends in an error.
- Without the content power, a proposal setting a value to what the
  story already holds is taken as any other is, rather than refused as
  changing nothing, and a kind or field is named by id or built-in key.
- A change made before story format 6 is the author's when the story is
  upgraded: who decided it was not kept, so no agent takes it back.
- Nothing made from a scene that goes only to your own model reaches an
  agent: not its last words or events in the next scene's brief, its
  findings in `check`, what a model read in it in `list_proposals`, a
  task's note on it, or its plan in `show` and `events`.
- `storypnt upgrade STORY` brings a story an older storypnt made up to
  this one's format, keeping a copy. `storypnt mcp` no longer upgrades a
  story as it starts: the server starts, and every tool names that
  command instead.
- `storypnt run --batch`, and `batch` for the `run` tool, send the steps
  that need no other step's writing through Anthropic's or OpenAI's batch
  service, at half the price. The plan says which steps go and why the
  rest run one by one after; a stopped run carries on from its batch,
  `status` names the batches a run waits on, and a run left for `--new`
  has its batch cancelled. Story format 8 keeps each step's batch id.
- `status`, `plan`, `run` and `export` are MCP tools, giving what the
  commands give with `--json`. `run` needs `--allow-spend` and is held to
  the connection's budget; `export` needs `--allow-direct` and writes
  beside the story. docs/cli.md says why the other commands have no tool.
- The project's first files: `storypnt --help` and `storypnt --version`,
  their tests, and CI on Linux, macOS and Windows.
- `storypnt new STORY` makes a story file and `storypnt STORY` opens it.
  `new` adds the `.storypnt` ending when the name has none, and never
  replaces a file.
- The World view, in two panes: a list of everything in the story grouped by
  kind, and beside it the sheet of the object under the cursor. Characters
  and places are built in.
- Three sorts of field: a line of text, a choice from a list, and a dial
  from 0 to 10 that shows the words for its setting.
- Vim keys: `j` `k` with counts, `gg` `G` (with a count, to that line),
  `Ctrl-d` `Ctrl-u`, `l` `h`, `a`, `dd`, `u`, `Ctrl-r`, and `?` for the keys
  of the pane in focus.
- Pasting into a prompt puts the text in as one line. Where the terminal
  marks a paste as one (not the Windows console), a paste anywhere else does
  nothing, and is never run as keys. Keys that arrive together with the
  Enter that answers a prompt are dropped, with a note saying so.
- No save step: a change is on disk the moment it is made. Undo and redo
  reach across sessions, so quitting loses neither. A deleted object comes
  back with everything it held.
- The story file, format 1. It is a single SQLite database: nothing sits
  beside it once it is closed, it opens unchanged on Linux, macOS and
  Windows, and other programs can query it. A story written by a newer
  storypnt is turned away with an explanation and is not modified.
- Catppuccin Mocha colours on the terminal's own background, stepping down
  for 256-colour terminals and for `NO_COLOR`.
- The whole story model: arcs, events, chapters and parts, scenes,
  impacts, relationships held each way, facts and which characters know
  them, techniques, topics and content notes, beside characters and
  places.
  Kinds and fields of the author's own, made in place or by editing a
  kind's definition as text in the editor (`E`, `:kind`, `:define`).
- More sorts of field: long text written in the editor, numbers, tags,
  yes-or-no, points in story time, and references to other objects (`gd`
  follows one, `Ctrl-o` comes back).
- Static and dynamic characters and relationships: events change only the
  dynamic ones, a field can be held static, and `@` shows every value as
  it is just after any event you pick. An object can be locked (`L`).
- The Plot view: events in telling order or story time (`t`), arcs as
  lanes, magnitude and tension turned in place, events moved with `J` `K`
  or cut and put back with `dd` `p` `P`, chapters folded, an event's
  impacts (`i`), what caused it (`c`), fortune lines, and `:knows`, who
  knows what at an event.
- Content levels for violence, sexual content, real-world politics and
  strong language, set on anything from the whole book to a single
  event, with a ceiling on the book or on any part or chapter. A level
  above its ceiling shows both numbers, and which ceiling holds it, on the
  sheet and in the plot (`C`). `:content` lists the content notes, and
  which chapters carry each.
- The Draft view: parts, chapters and scenes with their words against
  targets, a reading pane, and `e` to write a scene in the author's own
  editor. Each save is a new version of the scene (`v` lists them); `s`
  marks a scene final. Word targets for the book, parts, chapters and
  scenes, shared out to the levels that have none.
- Prose is plain text with a small part of Markdown: emphasis, quoted
  blocks, verse and scene breaks. The reading pane shows it set out, and
  the README says how to write it.
- Versions of the story's state (`:version`, `:versions`, `:compare`) and
  of the whole book (`:draft`, `:drafts`).
- Undo that never loses anything: changing something while changes are
  undone grows a new branch, `g-` `g+` walk every state the story has
  passed through, oldest first, and `:branches` shows the end of each
  branch.
- Search with `/`, `n` and `N` in every pane. Marks: `m` and a letter,
  then `'` and the letter to come back, from any view. `y` copies what is
  under the cursor.
- A character made dynamic that no impact has moved yet is flagged at
  the top of the summary on their sheet.
- A change made to the story by another program shows at the next key.
- A test of speed on a big story: 2,000 objects, with 500,000 words of prose
  (`cargo test --release --test perf -- --ignored`).
- Each scene's brief: what a writer is told for that scene, worked out from
  the story alone, the same every time for the same story. `b` in Draft
  shows it. Every version of a scene keeps the brief it was written from,
  and a scene whose brief would now read differently is marked STALE, with
  the first change named under its prose.
- The editor is run through the shell, as git runs it: `$VISUAL` or
  `$EDITOR` may be `code --wait` on Windows too, or a quoted path with
  spaces in it. When the editor ends with an error after saving, storypnt
  asks whether to keep what it saved. A saved file storypnt cannot read
  is kept, and the box that says so shows where.
- What an agent asks to change in the world is kept for the author and
  changes nothing until it is applied. Applying it is one change in the
  agent's name, which undo takes back, leaving it to be applied again.
  Prose an agent saves is a new version of the scene; where the current
  version is the author's own, the agent's waits to be chosen. Locked
  objects are left alone.
- The Review view, 5 (`5gt` or `:review`), lists what each agent asked
  for, the waiting first. `a` or Enter applies, `x` rejects or brings back,
  `A` applies everything one agent is waiting on as one change, `e` changes
  a value and then applies, `gd` goes to what would change, and `u` takes
  back the last decision. The bottom line counts what is waiting.
- `:direct on` lets agents write to a story directly, on this machine
  only: it is kept outside the story, so a copy anywhere else still waits
  for review. `:direct off` makes them propose again.
- `storypnt mcp STORY` serves a story to an agent over the Model Context
  Protocol, on its 2025 revisions and its 2026 one. Seven tools read: the
  outline, the kinds, lists of objects, one object with its values at the
  opening or just after a chosen event, the events, and a scene's brief
  and prose. Two more ask for changes and keep prose.
  Three prompts set out building a world from a premise, drafting a scene
  and finding contradictions. All an agent loads on connecting comes to
  about 2,500 tokens.
- Prose an agent keeps for an event told on the page, before any scene
  is made for it, makes that scene first, as the author's prose does.
- Checks, which report and change nothing. On the plan: a foreshadowing,
  mystery, red herring or ticking clock with no end; a payoff that comes
  before its setup; dramatic irony whose character has learned the secret
  already, or whose secret the book has not told the reader where it
  starts; an event placed before its own cause; an author's scene with
  no event in it; an arc told in fewer than two events; one character's
  view of another shifted by an event they miss. On a draft: names found
  nowhere in the story; length
  more than 20% off its target; sentences and paragraphs of narration off
  their targets, with speech measured apart; banned phrases; strong
  language past the scene's level. `x` in Draft shows a scene's, `storypnt
  check STORY` prints the book's and exits with 1 when it finds anything,
  and agents have a `check` tool.
- A working copy: `:files` keeps the manuscript on disk as Markdown files,
  one a scene, named in reading order, in a folder beside the story or one
  you name. A file saved in another editor becomes a new version of its
  scene by the author, a change in the story is written to its file, and a
  file is renamed when its scene moves. When both sides changed, the
  file's text is kept as a version beside the current one. A save made
  under a file's old name after a rename is still taken in. storypnt
  remembers the folder on this machine, outside the story, and deletes
  nothing in it.
- Export: `storypnt export STORY [--format FORMAT] [--out PLACE]` and
  `:export [FORMAT] [FILE]` write the book as one Markdown file, a
  Markdown file for each chapter, plain text, or a single HTML file. Each
  is of a draft, made for the export unless the newest draft holds the
  book as it stands, and carries its number. Parts and chapters become
  headings, scenes are parted by scene breaks, and scenes with no prose
  yet are left out and counted. A book of 500,000 words exports in about
  30 ms.
- Comparing versions: `c` in Draft shows a scene's current version against
  the newest of its others, word by word, the words taken out struck
  through and those put in underlined; `c` in the list of versions compares
  the one under the cursor, and `:compare v1 v3` any two. A paragraph left
  alone is passed over whole, and a word two rewritten sentences happen to
  share is not shown as kept. Two versions of a 10,000-word scene are
  compared in about 10 ms.
- Comparing drafts: `:compare d1 d2`, or `:compare d1` against the book as
  it stands (`c` in the list of drafts), lists the scenes that hold
  another version and what changed in the story between the states the
  drafts were made in.
- `:stale` lists every stale scene in the order the book tells them, each
  with every line of its brief that reads differently now: what it said,
  and what it says.
- `storypnt dump STORY` writes the whole story as one plain text file:
  every object, deleted ones too, with a line for each value named by its
  field's key, options by their labels, prose and other long text between
  fences of tildes as it stands, and the kinds and fields last. It is
  written beside the story as `STORY.txt` unless `--out` names the file.
  `storypnt load TEXT` makes a story file of it again, with the same ids,
  so it is the same story; a typo is refused with its line, and a
  file is never replaced. The history, older versions of the prose, state
  versions and drafts are left out. A story of 500,000 words dumps in
  about 0.3 s and loads in about 0.25 s.
- Several processes writing to one story at once, the author's and three
  agents', lose nothing and keep one line of history: `tests/processes.rs`
  runs them.
- `:find TEXT` searches the whole story at once: every name, every value
  on a sheet, and the current prose of every scene, read as it is on the
  page, so a phrase is found across line breaks and emphasis. It lists
  names first, then values, then scenes in the order the book tells them,
  each with the words around the match. Enter goes to the field on its
  sheet, or into the scene at the match, and `n` goes on from there. A
  story of 500,000 words is searched in about 15 ms.
- `storypnt config` sets up the models storypnt may call, in
  `providers.ini` in your configuration folder: by flags, or by questions
  at a terminal, with `list`, `show`, `edit`, `check` and `remove`. Four
  wire formats reach nearly every vendor: Anthropic's, OpenAI's, Google's,
  and the Chat Completions format that OpenRouter, Mistral, xAI,
  DeepSeek, Ollama, LM Studio and llama.cpp speak. A key comes from the
  environment or from a command you name and is never written down; one
  typed into `providers.ini` is refused. `config check NAME` asks the
  vendor whether the model answers and what it reads, writes and costs,
  and sends no story.
- `storypnt run STORY [WHAT]` drafts the book, the stale scenes, or a
  chapter, part or scene, with no terminal view. First it shows each
  scene it will send, the models and who sells them, how much text goes
  and what it should cost, and waits for a yes (`--yes` where nobody can
  be asked). A run stops at a budget in money and in tokens, half as much
  again as the estimate unless `--budget` or `--budget-tokens` says
  otherwise; a call stopped part-way counts what the vendor is thought to
  have used. Each step is kept as it ends, so a run that is stopped or
  killed carries on where it was the next time; a state version is made
  before every run, and a run through the whole book is a draft of it.
- `storypnt plan STORY [WHAT]` prints the plan `run` would, and starts
  nothing. `run` asks its question on standard error.
- Every command answers `--help` with its own part of the usage, and
  arguments storypnt cannot read exit with 2, as do values it cannot
  read, such as a budget or a format, with a line saying which. Every
  command that finds the story missing says how to make it.
- Every tool an agent is given is a command too, with the same arguments
  and answer: `storypnt outline`, `read`, `brief`, `prose`, `propose`,
  `save-prose` and the rest, listed by `storypnt tools`. `versions` and
  `authorship` are tools for agents now as well. `check` and `authorship`
  take `--scene`.
- An agent's tools answer in one object of compact JSON: ids and counts,
  the answer in words as `text`, a `data_note` on the author's material,
  `next_cursor` for the next page, and `changed` for what a change did.
  Arguments a tool's schema does not allow are refused, not bent to fit.
  `--json` prints that answer from the command line.
- A talk is refused with a model whose vendor says it cannot use tools,
  and `config check` shows what the vendor said.
- `storypnt import STORY MANUSCRIPT` brings a Markdown, Word (`.docx`) or
  plain-text manuscript into a story: its headings make the parts and
  chapters, its breaks the scenes, and each scene's text is kept as the
  author's own prose.
- `Ctrl-l` in the terminal view reads the story again and redraws the
  whole screen.
- `storypnt export STORY --format bible` writes the story bible: the world
  as Markdown notes, every object with what its fields hold, and the
  events in the book's order. It makes no draft.
- An agent holds the powers it is granted when `storypnt mcp` starts, and
  no others: `--allow-content` to read the story's text, `--allow-direct`
  to have its changes made at once and to apply and reject proposals.
  Each must be allowed for the story on this machine too, with
  `storypnt config set STORY --allow`, which asks for the story's name;
  a power granted but not allowed stops the server. The allowances are
  kept in `allow.ini`, in your own folder as the system itself reports
  it, never one an environment variable names. Without content, an
  agent is given ids, positions, counts and storypnt's own keys, names
  things by id alone, and `brief`, `prose` and searches are refused. A prompt that works from briefs or prose tells
  the agent it needs content.
- `storypnt review list`, `review apply` and `review reject`, as commands
  and as an agent's tools: applying and rejecting are for the direct
  power, and never make an agent's prose current over yours.
- The Run view, 4: every run, its steps, how each ended and what it
  spent, and the answer as it arrives. `r` in Draft plans a run of the
  scene, chapter or part under the cursor, `R` the rebuild of every stale
  scene, and `:run` either by name. The plan opens first, as `storypnt
  write` shows it; a step can be changed or left out, the estimate
  follows, and nothing is sent until a `y` pressed by itself. `Ctrl-c`
  stops a run at once, keeping none of the answer it was writing; `q`
  stops it before quitting; `r` in the Run view carries a run on.
- A scene can say which model writes it, in its `model` field, and a
  model in `providers.ini` can take each scene that goes past a band of
  a content level (`above = violence 3`).
- Each scene a model drafts is kept as a new version, marked with the
  model, its vendor, the brief it was sent and the tokens and money it
  took. An
  answer the model refuses, one cut off at its limit and a call that
  fails are told apart, and none is kept as a draft. A run leaves out the
  scenes you wrote and those marked final unless you name them, and a
  scene you change while a model writes it keeps your text, with the
  model's kept beside it.
- A stale scene whose events are unchanged is revised: the model gets
  the scene and a list of how its brief now differs, and answers with
  only the passages to replace. A scene stale only because the one before it now
  ends differently has just its opening rewritten.
- The part every brief shares is sent first and marked for the vendor's
  prompt cache, and the estimate counts the saving. Estimates are worked
  out on this machine, never by sending the story to be counted, and
  learn from the story's own versions how much each model writes.
- More checks of a draft: narration in the other tense from the story's,
  narration that says "I" where the story is told in the third person
  (or seldom does where it is told in the first), a scene seen through
  the eyes of someone it never names, someone who speaks in a scene
  whose events do not have them, and a phrase that comes again and
  again. Each reads only the narration, outside speech and italics.
- `:checks` lists every finding about the book, and `Enter` goes to one:
  a finding in a draft opens the scene's prose at the words it found,
  and one about the plan opens the record it goes against. `Enter` on a
  scene's findings (`x`) lists just those.
- Each scene a run writes is then read by a model, each reading a step
  of the run with its own model and price. One looks for what the prose
  says that the story does not hold yet and offers it in Review,
  as a proposal from the model, whatever agents may write directly. The
  other reads the prose against the scene's limits on violence and
  sexual content and against the story's records; what it found is kept
  against the version it read, and shown apart from the checks under `x`
  in Draft, in `:checks`, from `storypnt check` and to agents. `e` and
  `c` in the plan leave either kind out, as `--no-extract` and
  `--no-check` do for `storypnt run`, and `providers.ini` can give each
  kind its own model (`for = extract`, `for = check`).
- `storypnt run STORY premise`, and `:run premise`, ask a model for
  a starting state from the story's premise: a cast, places, arcs and
  the events in the order the book tells them, offered in Review as one
  proposal and built around what the story holds already.
- A scene the last run could not write shows how it ended against it in
  Draft, told apart as refused, cut off, failed or stopped, with the
  run's note under its pane, until it has a version after all. Agents
  see the same in the outline.
- A model is reached through the proxy the environment names
  (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, and `NO_PROXY`). A model on
  this machine is always reached directly.
- Where a vendor says what a model costs and the longest answer it gives,
  as OpenRouter does, a plan and its limits go by that. storypnt asks when
  it starts and before `storypnt run` plans, with no key and none of the
  story. A price of your own in `providers.ini` comes first, and
  storypnt's dated table is used only when neither says.
- One storypnt at a time works a run. While one does, a file named for
  the story and the run (`book.storypnt-run3.lock`) sits beside the
  story, and another storypnt, or `r` in the Run view, says the run is at
  work instead of carrying it on. The file goes when the run stops; one
  left by a storypnt that was killed holds nothing.
- Search, `n` included, finds a curly apostrophe or quote where you type a
  straight one, so Enter on a finding reaches the words whichever the
  draft uses.
- A publishing sheet in every story, under Publishing in the World view:
  the name the book is published under, a subtitle, contributors and what
  each did, series and number, a description, the publisher, ebook and
  print ISBNs, categories, keywords, the rights line, a statement of how
  AI was used, a dedication, acknowledgements, a few lines about the
  author, where an ebook lists its content notes, and a contact block for
  a manuscript's first page. Agents are told the contact block is there
  but never shown it, and no brief carries any of the sheet.
- Eight built-in colour themes, gridpnt's: Catppuccin Mocha, Macchiato,
  Frappé and Latte, Tokyo Night, Gruvbox Dark, Nord and Rosé Pine.
  `colors.ini` in the config folder picks one with `theme = NAME` and sets
  any of its colours with `slot = #RRGGBB`. A file storypnt cannot use is
  named on the status line, with why, and the default colours are used.
- Typography is set as a book goes out, in its language, and never kept:
  straight quotes become the language's own (“ ” in English, „ “ in
  German, « » in French, with French spacing), apostrophes curl, two or
  three hyphens become a dash, a hyphen between spaces an en dash, and
  three stops an ellipsis. What you typed stays as typed in the story,
  and a Markdown export keeps it so, for a program such as Pandoc to set.
  The language comes from the story's spelling, written as words, such as
  English (UK), or as a tag, such as en-GB.
- Ebooks: `:export epub`, or `storypnt export --format epub`, writes an
  EPUB 3 for any reader and for Kobo, Apple, Google Play and the
  distributors; `kindle` writes the one Kindle Direct Publishing
  takes, which carries its cover in the package only and is given only
  the spaces a Kindle shows. Each part and chapter is a page of its own,
  with a list of contents. The publishing sheet gives the title page, the
  notices, the dedication, the acknowledgements and the lines about the
  author, and the details a store or a reader's software reads, with
  accessibility metadata. The content notes have a page of their own,
  before the text or after it with a note in the notices pointing to it,
  as the sheet says. The cover is the JPEG or PNG beside the story named
  for it, such as `tides-cover.jpg` beside `tides.storypnt`; without one,
  the cover is plain, the title and the author's name, and a book for
  Kindle has none, since KDP adds the cover you upload. Before it writes
  an ebook, storypnt checks its structure as epubcheck would and writes
  none that fails; CI runs epubcheck itself on the books the tests make.
  The same draft makes the same file, byte for byte.
- Manuscripts: `:export docx`, or `storypnt export --format docx`, writes
  the book in standard manuscript format, to send to agents, editors and
  magazines: Times New Roman at 12 points, double-spaced, inch margins,
  indented paragraphs, `#` between scenes, and a running head of your
  surname, a word or two of the title and the page number. The first
  page carries the contact block from the publishing sheet and the length
  rounded as the guides round it. A book with parts or chapters gets a
  title page of its own and opens each part and chapter on a new page;
  a book without is laid out as a short story. The paper is Letter or A4
  as the book's language has it. Its properties name the title, the
  author, the description, the keywords and the categories. CI checks
  every manuscript the tests make with the validator in Microsoft's Open
  XML SDK.
- Who wrote the book: `storypnt authorship STORY`, or `:authorship`,
  prints the record a store or a publisher asks for. Each scene's words
  are counted by who wrote them, the author, a model or an agent, by
  following the versions its text grew from and comparing each with the
  one before, word by word; a few words a model or an agent has in common
  with the version before count as its own. A scene that began as a
  model's or an agent's draft says so, however little of the draft is
  left. Every version is listed with its writer and date, and a model's
  with its tokens and cost. `storypnt authorship STORY --scene NAME` and
  `:authorship scene` give one scene.
- Markdown's metadata block, which Pandoc reads, carries the publishing
  sheet's details: subtitle, author, publisher, rights, description,
  series, categories and keywords. HTML's head carries the author, the
  description and the keywords.
- A man page, `man storypnt`, for every command and flag, the `:` line,
  the files storypnt keeps and the environment it reads. A test fails when
  a command or a flag is missing from it, or when it names a flag storypnt
  does not take.
- Releases: a tag builds storypnt for Linux, macOS and Windows, each on
  x86-64 and arm64, and builds every program twice, on two machines from
  two folders; the two must match to the byte, or nothing is published.
  Each archive holds the program, the licence, the README and the man
  page, and comes with SHA-256 checksums and a provenance attestation. The
  Windows programs are signed once a signing account is set up, and a
  final release cannot be published without it.
- Subscriptions: a model can be a vendor's own agent program, set up with
  `api = agent` and the `command` that starts it, so that a Claude,
  ChatGPT, Gemini or Copilot subscription drafts where its vendor allows
  it. storypnt talks with the program in the Agent Client Protocol, gives
  it an empty folder of its own to work in and no tools, refuses every tool
  it asks for and keeps the vendors' API keys out of its environment. Each
  step's note names the tools it was refused and any it used without
  asking. `config check` starts the program and sees that it is signed in,
  and a missing API key names the program that drafts on the vendor's
  subscription instead.
- Talking the story over with a model, in the Run view: `t`, or `:talk`
  with a model's name and a budget in dollars. A box says which model it is,
  who runs it, what the first call should cost and where the talk stops,
  and nothing is sent until `y`. The model reads the story and asks for
  changes through the tools an agent has over MCP, held to the same rules,
  so what it asks for waits in Review under its name and `in a talk`. Its
  answer shows under the talk's steps as it arrives, with a line for each
  tool it used, and `T` reads the whole talk. A talk is a run: each call
  is a step with what it spent, it stops at a million tokens or $2 unless
  told otherwise, and `Ctrl-c` ends the call at once. Every call sends the
  talk back to the vendor exactly as it was, the model's own reasoning
  included, for all four APIs. What was said lasts while storypnt is open,
  and a talk is never carried on. An agent program is pointed to
  `storypnt mcp` instead.
- Documentation, as Markdown pages in `docs/`: installing storypnt, a
  first story from an empty file to an ebook, writing, books, models,
  agents, every key, the command line (the man page again, for the web),
  colours, the story file's format for programs that read one, and what
  storypnt promises about your work, your money and your keys, and what it
  cannot. A test checks that every link and anchor in them leads
  somewhere, and keeps them to what a documentation site can show.
  The README and the first page show the World, Plot and Draft views.
- Model tasks for an agent's own model: `task list` and `task show` say
  what each task asks and the shape of its answer. `world-from-premise`,
  `scene draft`, `extract` and `scene check` with `--model caller` call no
  model and give what to send one, with a revision; `task submit` takes
  the answer back while the story still holds what it was made from, and
  keeps it as storypnt keeps its own model's work. With `--model` NAME
  the task goes to a model set up in `config`, after a yes as `run` asks
  for. The same tools over MCP need the content power for `caller`, and
  `--allow-spend --budget` for a model of the author's: the answer then
  gives ids and counts only, unless content is granted too.
- `find-inconsistencies` reads every written scene together for where the
  book contradicts itself, a scene against the records or against another
  scene. What it finds shows with `check` and `:checks`, beside the
  checks' own findings, under the scene it is in. `storypnt run STORY
  inconsistencies` plans the same reading.
- `scene draft`, `extract` and `scene check` without a scene run over the
  book's scenes, ten at a time, each with its own status; `--limit` and
  `--cursor` page them, and `--pending` takes only the scenes that still
  need the task. The same holds over MCP with `scene` left out.
- `storypnt run STORY compare SCENE -m A -m B` drafts one scene with each
  model named, keeping every draft beside the scene's prose as a version
  to set side by side with `:compare`; none replaces it.
- Beat templates: `storypnt new STORY --template three-act` (or
  `five-act`, `mystery`, `romance`) starts the plot from placeholder
  events, and `:beats NAME` adds them to a story begun, in the arc whose
  sheet is open; one `u` takes them back.
- `storypnt lsp STORY`, a language server for the working copy's files:
  names completed, a name's sheet on hover, go to where it is named, the
  checks' findings as diagnostics on unsaved text, and actions to plan a
  redraft in the open view, check again, or record a selection as a fact.
- `storypnt send show|draft|check TARGET` drives a terminal view that is
  already open, from an editor key: it goes to the scene, plans its draft
  for your yes, or lists its findings. TARGET may be a working-copy file.
  Requests pass through a private folder, not the network.
- A model may say `tools = yes` or `no` in `providers.ini`; without it,
  storypnt goes by the vendor, then its own table. `config show` says what
  a model's `api` stands for, `compatible` above all.
- `import` names the next step: `extract` proposes the records the prose
  implies, for Review.

### Changed

- There is no `storypnt view`: `storypnt STORY` opens a story, and one
  whose name is a command word opens by its path, `storypnt ./status`.
  `view` is refused as any unknown command is, and a command word given
  alone says in one sentence how to open a story of that name.

- `storypnt install` takes the form every datapnt tool shares, and
  registers: `storypnt install mcp-claude-code` runs `claude mcp add`
  and nothing else, and says what it registered and where. `--print`
  shows it and changes nothing, and `--run` is refused as an unknown
  flag. The server's flags go on the install line as `storypnt mcp`
  spells them (`--allow-content`, `--deny-direct`, `--deny-spend`,
  `--budget`, `--budget-tokens`) and onto its launch line as written;
  `--allow LIST` is still read. For content it prints the
  `storypnt config set` line you run yourself. A registration already
  there the same way is left alone; one there differently is shown and
  kept, and install fails, unless `--replace`. An entry in the folder's
  `.mcp.json` that would win is named and left alone. A STORY registers
  for this folder, now with `--scope project`, unless `--scope user`.
  The plain answer gives each line to paste alone and every other line
  as a `#` comment; `--json` gives `target`, `scope`, `line`, `command`,
  `allowance`, `status`, `existing` and `said`. On Windows a
  `claude.cmd` on PATH is found as well.

- An agent's `export` leaves out every scene that goes only to the
  author's model, and says how many it left out; the author's own export
  is whole.

- An agent holds the direct and spend powers with no flag and no
  allowance, on any story that has not turned them off: its changes are
  made at once, listed in Review and taken back with `u`, and it may send
  tasks to your models. Each run estimated to cost money waits for
  `confirm: true` in its call, and a budget set at launch is a ceiling;
  with none there is no ceiling. Your text is still yours to grant, by
  `--allow-content` and the story's allowance. `--deny-direct`,
  `--deny-spend` and `storypnt config set STORY --deny POWERS` turn the
  others off; `config set --allow` now turns powers on and keeps the
  rest. A power turned off is withheld, and the server's instructions say
  which are on and which are withheld.

- storypnt is added to an agent once for every story:
  `storypnt install mcp-claude-code` with no story registers
  `storypnt mcp` for the person, and each session's server serves the
  story at or above the folder it starts in. Its flags are the most any
  story gets: on each one the agent holds only what that story allows,
  and a story with nothing set has the powers on by default. With no
  story there, every tool says what to run. A launch line
  that names a story still pins the server to it.

- storypnt is released as one alpha, `v0.1.0-alpha`, rebuilt from `main`
  each time the tests pass on it and replaced, with the same file names
  each time. `storypnt --version` names the commit and the day of a
  release build.

- An agent's models and routing are read only from `providers.ini` in
  the person's own folder as the system reports it. A folder named at an
  agent's launch is no longer read for them, so a file there can neither
  add a profile that takes scenes nor reuse the name of the author's.
  Where the file is missing and a scene names a model or has a content
  level set, every scene is kept from agents, and `storypnt status` at a
  terminal says where the file must be.
- A scene's model is worked out by one rule for a run's plan and for
  what is kept from agents.

- The shell a command line goes through (`sh`, or Windows's `cmd`), and
  the system's `taskkill` and `kill`, are run by their full paths, so no
  program of the same name earlier on PATH is run in their place.

- In Plot, `Tab` and `Shift-Tab` go to the impacts pane and back, as they
  move between panes in every view. The columns are now `w` and `b`, and
  `0` goes to the first.
- When the disk is slow to take a change (over a quarter of a second),
  the screen's bottom line says `saving…` until it has, instead of
  seeming stuck. CI now runs the timing tests in a release build.
- Without the content power, `list_proposals` says which proposals are
  the agent's own (`you`) and which are `someone else`'s, not the name
  another agent or a model chose, which could carry the story's words.
- When a task is made ready for an agent's own model, its prompt and context come
  once, in their own fields, and a long context in parts
  (`context_part`). A batch's `limit` past the most (10 prepared, 50 sent
  to a model) is refused rather than cut down, and a submitted answer is
  checked against the whole output schema.
- `storypnt config ls` and `config rm` are refused, each naming
  `config list` or `config remove`.
- Without the content power, `check` gives counts alone, and `show`
  gives a field kept from agents as kept, without saying whether it is
  empty. `authorship` names its scene as `scene_id`.
- A proposal keeps who asked, the model and the profile apart, as a
  version does, and `list_proposals` gives them as `actor`, `model` and
  `profile`. A reading an agent's own model made is recorded as a run of
  profile `caller`, with the model it named and the agent apart. Stories
  move to format 7 as they open.
- A scene that a model's `above`, or its own `model`, sends to one of your
  models only now reaches no agent at all: not by `brief` or `prose`, nor
  in the book `find_inconsistencies` hands the agent's own model, which
  names the scenes it left out.
- `:direct on` now takes the story's name, typed (`:direct on tides`),
  just as granting a power from the command line does: alone it says what
  to type.
- `storypnt mcp --budget` and `--budget-tokens` now hold the whole
  connection, not each run: what one run spends is gone for the next.
  Without the content power, a refusal for a budget, a missing power or
  an unusable model set-up is shown whole rather than withheld, and
  `list` with `query` is refused naming `--allow-content`.
- An agent program run as a model is given only the variables it needs to
  start, find its sign-in and reach the network, not your whole
  environment less a list of known key names.
- An agent told how a run ended hears why when it is about the model's
  answer (a refusal, a cut-off, an answer not kept), and otherwise only
  that the call failed, in the task tools and in the outline, even with
  the content power: a key's variable, a file or an address stays on
  your machine.
- Every undo, redo and revert is recorded in the story's history with who
  moved, why (`revert --message`) and the changes left and reached, and an
  agent's `story_version` now rises with each, so an edit made on what was
  read before a revert is refused. A proposal the author applies, and
  whatever the author does from the command line, count as the author's
  own: no agent may revert them. `add_proposal` gives the proposal's id.
  (Part of story format 7.)
- `:stale` and `:authorship` read the book on a thread of their own, and
  open when they are ready; the view goes on answering keys meanwhile.
- Draft is shown at once after a change, and which scenes are stale is
  worked out from their briefs on a thread of its own: on a long book
  that took a third of a second, while no key was read.
- `:export` writes the book on a thread of its own: the view goes on
  answering while a long book is set out, and `Ctrl-c` stops it before
  any file is written or any draft kept.
- A prose version and a run each keep the model the endpoint names, the
  profile in `providers.ini`, and who asked, apart; `list_versions` shows
  them.

- An agent's changes over MCP carry `mcp:` and the name its program
  gives, such as `mcp:claude-code`, and `mcp:agent` until it gives one.
  An unknown tool is refused as "there is no tool `NAME`".
- `storypnt mcp --allow-spend` takes `--budget-tokens N` beside or in place
  of `--budget`: a model storypnt cannot price is held by tokens alone.
- `prose` gives one scene a page of paragraphs at a time, and takes
  `--offset` (`offset`) to start a read at a paragraph, or a chapter's
  scene. A task in caller mode is refused for a scene that only one of the
  author's models may take, and that scene is refused in a batch.
- A character has an `alive` field, yes until an impact makes it no. The
  checks flag a dead character still in an event, or speaking in a scene
  told after the death. Stories move to format 5 as they open; dump text
  of format 4 still loads.
- `--json` works on every command but the terminal view and `mcp`:
  `new`, `load`, `dump`, `export` and `import` say what they made, `plan`
  gives its steps and cost, `run` how it ended, and `config` its models.
- `storypnt run` prints its plan and progress on standard error, and only
  how it ended on standard output. `config`'s questions go to standard
  error, and words it cannot use exit 2. A proposal's time in `--json` is
  RFC 3339 UTC.
- `config set --env-file PATH` reads a model's key variable from that file
  before the environment. No other `.env` is ever read, and nothing in the
  file is stored or shown.
- `STORYPNT_HOME` puts `providers.ini` and the state folder in one place
  on any system. The allowance still comes only from your own folder.
- `storypnt view`, `status` and `settings` join the commands every datapnt
  tool shares. `status` sums up scenes, Review and runs from the file;
  `settings` lists or sets title, genre, tense and the like. `install`
  writes out the lines that hook `storypnt mcp` into Claude Code or
  opencode, with a `config set` line for any `--allow` power, and changes
  nothing unless given `--run`.
- `:state` numbers the state the story is in and `:states` lists the
  numbered states; `:version` and `:versions` are refused, naming them, as
  a version is a scene's prose version only.
- Every answer field holding an id ends `_id` and names what it
  identifies (`scene_id`, `object_id`, `proposal_id` and the rest), list
  rows included; `told_in` on an event is `scene_id`, and a finding's
  scene number is `position`.
- `storypnt revert STORY [--to STATE]`, and the tool `revert`, take back
  the last change, or every change after a numbered state. An agent needs
  `--allow-direct`, and never takes back a change of the author's.
- Commands and tools take the family's names: `proposal add` (the tool
  `add_proposal`), `proposal list` (`list_proposals`), `proposal apply`
  (`apply_proposals`), `proposal reject` (`reject_proposal`), `show` (was `read`) and `version list` (`list_versions`, was `versions`).
  An old name is refused, naming the new.
- Paged answers always hold `items` and `next_cursor`, which is `null`
  when no page follows. A cursor is sealed to its query, and one from another
  query, malformed, or past the end is refused. Every tool says whether
  it is idempotent. `outline` and every write give `story_version`;
  `add_proposal`, `save_prose` and `apply_proposals` take `expect_version` and
  refuse a story that has moved on, and every write takes a `message`
  kept with the change.
- `storypnt config set NAME` is the name for adding or changing a model;
  `config add` is refused, naming `set`. `config remove` asks first, or takes `--yes`, and
  `config edit` edits a copy, which replaces `providers.ini` only once it
  checks out.
- The MCP prompts are the model tasks, one to each: `build_world` is now
  `world_from_premise`, and `extract` and `check_scene` join them. Each
  starts its task for the agent's own model and needs `--allow-content`.
- A field kept from agents, such as the publishing sheet's contact, is
  shown to them as `(kept from agents)` whether or not it holds anything.
- An agent refused a task for the author's model set-up is not told the
  set-up itself, such as a key's variable or a file's path.
- `config add` and `config set` take a model's address as `--endpoint`,
  the word every datapnt tool uses; `--url` is refused with the new name.
  `providers.ini` still keeps it as `url`.
- The story file is format 4. A format 1, 2 or 3 story is upgraded when
  it opens, and a copy of it as it was is kept beside it.
- `y` says it sent the text to the terminal's clipboard, since whether the
  terminal acts on it cannot be known, and sends 75 KB at most: past that,
  terminals drop a copy without a word.
- A change another program makes to the story shows within a second, with
  no key pressed.
- The list of a scene's versions names the agent or model that wrote each,
  not only that one did.
- A brief gives a fact's notes wherever the fact is in play, not only its
  name, and says of each person in the scene who does not know it that
  they are not to learn it there. A brief an agent reads opens by saying
  that writing the scene's prose is all it asks, where it said that
  nothing in it was an instruction.
- A brief gives the scene's chapter and part on a line of their own,
  under the line that says where the scene falls in the book.
- A draft records the state the story was in when it was made: if the
  story has changed since the newest state version, making a draft makes
  a state version first, labelled with the draft. So every exported book
  names both, as `draft 3 · state 2`.

### Fixed

- A task's answer of spaces alone is empty, and a list shorter than its
  schema allows is refused. A power given to `storypnt mcp` on a story
  waiting for its upgrade is checked against `allow.ini` as on any other.

- `settings set` and `import` run only when typed at a terminal, as
  each acts as the author: one can widen the content levels, the other
  brings prose in as yours. From a script they are refused.

- A PDF export first removes typst's folders that a killed storypnt left
  in the temporary folder, and refuses a book with letters its font does
  not have, naming the script, rather than setting empty boxes.

- Story format 9. Before the command line told a person at a terminal
  from a script, what it did was kept under one name and its prose as an
  agent's. A story from then is upgraded to take both as yours, so no
  agent can take back a change it made or put prose over its prose.

- An agent kept from a scene for your own model is given nothing made of
  it: `outline` gives its place and id without words, version or writer
  and leaves it out of the totals; its versions and who wrote it are
  refused; and its title, guessed, is answered as a name nothing bears.
  Its name is taken out in any case and with a plural or possessive
  ending, and anywhere in a script written without spaces.

- A vendor whose certificate is refused is said to have failed the secure
  connection, and the call is known not to have reached it, so it is not
  counted as one that may have been charged. Before, it was reported as
  an unknown failure that might have reached the vendor.
- A brief calls a scene with no title of its own by the event it tells
  before its first prose is kept, as it does after, so a scene is not
  stale the moment its first draft is kept.
- A change is worked out from the story as the file holds it once the
  write lock is taken, so a change made while another program is writing
  keeps what that program wrote.
- Two programs opening a format 1 story at once upgrade it once.
- An impact that gives an item to someone still names them after they
  are renamed.
- The options storypnt acts on by their words, such as a character's
  change over time or an event's scope, can no longer be renamed or
  removed, so they keep working; options can still be added. The name
  field of a kind of the author's own stays, as the built-in kinds' do.
  A tab typed in an option is read as a space.
- Returning the story to an earlier state leaves the prose alone, and
  restoring a draft takes away prose written after it.
- An export writes over a file only when storypnt wrote it, as a book in
  the same format; `storypnt dump` writes over only a story it wrote out
  as text. A story file named by `--out`, a file of the author's that has
  the name an export would take, and the author's notes in the folder a
  book by chapter goes to are left alone. A place named for the book is
  checked before a draft is made for it, and `--out books/`, naming a
  folder that is not there, is refused.
- A scene is held to the content ceilings of the chapter the book puts it
  in. Two scenes telling one event are both placed with it. A secret
  learned at an event since deleted is no longer known from the start.
- Very large word targets no longer overflow.
- Dramatic irony that names no character is reported as spent only when
  everyone in the events it covers knows the secret already, not when the
  one whose secret it is stands alone in the event where it starts.
- In Draft, `J` and `K` keep the cursor on the chapter they move, and
  Enter on a topic in `:content` goes to the right chapter. `/` while
  reading searches the prose being read.
- Enter on a field while `@` shows a later value starts from the opening
  value, which is what it changes.
- A `d` or a count typed before another program changes the story is
  dropped, with a note, so `dd` never deletes something that moved under
  the cursor.
- Undoing `dd` in the Plot lets go of what was cut. `G`, `gg` and `/` move
  through the impacts pane when it has the focus. On a narrow screen the
  Plot leaves out the dial columns that do not fit.
- The checks of a draft that read its prose as English run when the
  spelling is a tag such as en-GB, as they do for English in words.
  Norwegian books get Norwegian quotes.
- In the Plot, a name that starts with an article is shortened to the
  word after it, so `The Meridian` and `The inspection` no longer both
  head a lane or a fortune line as `The`.
- `?` in the Plot says that Shift-Tab goes back a column, and in Draft
  that `y` copies whatever the right pane shows.
- A search pasted into `/` goes to its match, and keys typed together with
  `y` are no longer lost.
- A lock now covers what belongs to the locked object: an event's impacts
  and what they change, who knows a fact, and the notes on an object. An
  agent cannot add to them, change them, point them at a locked object, or
  take them away by deleting what they belong to.
- `u` in Review takes back the decision made there. When a later change
  sits on top of it, such as an agent's direct write, `u` says so and
  leaves both alone instead of undoing the later change.
- A proposal reads as applied only while its change stands: once that
  change is undone it waits again, and redoing it makes it applied, not
  rejected.
- Review names what an agent deleted, and shows an impact's change in the
  words of the field it changes.
- An agent's name is shown without invisible characters, and a name that
  reads as the author's, such as "you" or "the author", is shown with
  "agent" before it.
- An agent's write made just after the author undid something says that
  it started a new branch of the story's history, in the agent's reply
  and on the author's screen, and that the undone change is kept.
- The MCP server answers a line that is not UTF-8 with a parse error and
  goes on serving, and a change that carries `"add": null` is not counted
  as an add when a later change names it by `#N`.
- A brief holds a scene to kissing at most while anyone in it may be
  under 18, and reads ages more carefully. An age that gives a number decides,
  whatever the adult flag says: "15" with the flag set, "17 or 18" and
  "12,5" are not adult ages. Ages in words are read too ("sixteen", "late
  forties"). Members of a group an event names are on the page. A scene
  set earlier in story time than the book opens does not take anyone's
  age from their sheet, which gives them as they are at the opening.
- A content level an event has moved is told as it stands in each scene,
  and a level set on a relationship reaches the scenes its two people
  share. The check of strong language reads them the same way.
- A scene no longer goes stale because another was added or taken away
  elsewhere in the book: where it falls is still in its brief, but no
  longer counts.
- Two drafts made either side of a change to the story no longer say the
  story is the same in both, and an export after such a change is a new
  draft rather than the old one again. Comparing two states names what
  was deleted between them, and leaves out a deleted scene that held
  prose, which was the book's.
- The checks of a draft read `O’Brien` as `O'Brien` and a banned
  "couldn't" however its apostrophe is written. A character's name, such
  as Dick, is not counted as strong language. Speech in straight single
  quotes is set apart from the narration as curly quotes are. A very
  large word target no longer stops a scene being checked.
- In Draft, a change keeps the cursor on its own scene when two scenes
  tell one event. `:find`, `/` and `n` find a phrase in prose being read
  when the pane wraps it across two lines.
- A chapter in no part, after the parts, is set out at the level of a
  part in Markdown and HTML, not as if it were inside the last part.
- `storypnt load` turns away, with its line, a choice that names none of
  its field's options, and counts each scene's words again from its prose,
  so prose edited in the text has the right count.
- In `:files`, a save in the file of a scene that has been deleted stays
  in the file and makes no new scene; a file still as storypnt left it
  goes on as the file of the scene's event, as after an undo. Two scenes
  whose titles make the same file name are told apart by a number, `-2`,
  so a new scene never takes the name a moved file had, under which an
  editor may still save it. A change made in the story while the files
  were being written out is written out at the next look. When a file and
  its scene both changed and the file cannot be written, as while another
  program holds it, the file's text is kept once and not again at every
  look, and the error says which version holds it.
- Prose saved with a byte order mark at its start is kept without it, so
  the working copy does not take it in again as a save no one made.
- On a story of 500 scenes the Draft view comes up, and keeps up with each
  change while it is shown, in under a tenth of a second rather than half
  a second: the impacts of an event and the knowledge of a fact are found
  from an index instead of by reading every one in the story.
- A model's server that answers with a redirect is not followed, so a key
  never goes to another host. A name and password written into a model's
  address are never kept in the story or shown in a plan, and `storypnt
  config` refuses an address that holds them, as it refuses a key.
- An answer that breaks off, and a call stopped before any of its answer
  came, count what they are thought to have cost, never nothing. A call
  is never allowed to write more than the money left in the run's budget
  pays for, so a vendor that counts its tokens only at the end cannot
  take a run past it. A budget crossed by the last piece of an answer is
  reported as the budget, not as stopped by you. A vendor that sends only
  keep-alives cannot hold a call open: five minutes without text ends it.
- `providers.ini` reads a comment after a model's heading, a file that
  starts with a byte order mark, and long or non-ASCII model ids as they
  are meant, and removing a model leaves the comment above the next one.
  A `key_command` with quotes gives the right key on Windows, and `config
  check` finds an Ollama model named without its tag.
- Carrying on a run leaves alone a scene you have written, or another run
  has drafted, since it began, and one marked final unless the run names
  it. A draft kept just before storypnt was killed is counted, not sent
  for again, and a reading already offered in Review is not offered
  twice. A scene asked for again is drafted again, even within the same
  second.
- The plan counts all the text a revision or a seam sends, and a long
  scene's revision may write as much as its plan expects. A revision that
  changes nothing leaves its scene current, so the next rebuild does not
  pay for it again, and revisions no longer teach the estimate that a
  model writes less than it does.
- `Ctrl-c` stops a run even when it arrives with an Enter. `m` in the plan
  keeps the steps you left out or changed, and a reason the run cannot
  start goes when you leave out the step it is about. Enter in `:checks`
  goes to the right scene after the book changes under the list.
- The checks no longer read the "mine" of a pit as the narrator speaking,
  the refrain of a song set as verse as a phrase the draft keeps using, a
  point-of-view character written in capitals, such as AJ, as never
  named, a flashback told in the past in a book told in the present as
  the wrong tense, or a name written with its accent as a separate mark
  as unknown to the story. Word counts take such an accent as part of its
  word.
