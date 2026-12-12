//! The tables of a story file, format 5.
//!
//! The format is meant to be read by other programs too, so it is kept plain:
//! every table is `STRICT`, which makes SQLite turn away a value of the wrong
//! type; settings are columns and rows rather than packed text; and every id
//! is random text. `docs/file-format.md` is the format's public guide
//! (FILE-007); the comments on each table below say the same beside it.

/// The number stored in the file's `user_version`. It rises whenever what
/// a story file holds changes, its tables or its built-in kinds, and a file
/// with a higher number is refused. (FILE-003)
pub const FORMAT: i32 = 8;

/// Stored in the file's `application_id`, so a story can be told from any
/// other SQLite database: the four letters `spnt`.
pub const APPLICATION_ID: i32 = 0x7370_6E74;

/// A new random id, made by SQLite itself. 64 random bits as 16 hex digits.
pub const NEW_ID: &str = "lower(hex(randomblob(8)))";

pub const TABLES: &str = "
-- A kind of thing the story holds: character, place, event, scene.
--   folded: starts folded in the World list (kinds that are mostly edited
--           from somewhere else, such as an event's impacts).
--   single: the story holds exactly one (the story's own sheet, and its
--           publishing details).
CREATE TABLE kind (
    id        TEXT PRIMARY KEY,
    key       TEXT NOT NULL UNIQUE,
    label     TEXT NOT NULL,
    plural    TEXT NOT NULL,
    position  INTEGER NOT NULL,
    built_in  INTEGER NOT NULL CHECK (built_in IN (0, 1)),
    folded    INTEGER NOT NULL DEFAULT 0 CHECK (folded IN (0, 1)),
    single    INTEGER NOT NULL DEFAULT 0 CHECK (single IN (0, 1)),
    deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1))
) STRICT;

-- An attribute every object of a kind has.
--   low, high, step: a dial's range, NULL for every other type.
--   target:   for a ref or refs, the kind it points at (NULL: any kind).
--   each_way: held once per direction, A to B and B to A (relationships).
--   content:  for a content dial, which one (sex, violence, …).
--   ceiling:  a content dial's ceiling rather than its level.
--   hidden:   kept by storypnt and not shown on the sheet (an order).
--   start:    the value a new object starts with, NULL for none.
CREATE TABLE field (
    id        TEXT PRIMARY KEY,
    kind_id   TEXT NOT NULL REFERENCES kind(id),
    key       TEXT NOT NULL,
    label     TEXT NOT NULL,
    hint      TEXT NOT NULL,
    type      TEXT NOT NULL CHECK (type IN
                ('line', 'prose', 'dial', 'number', 'choice', 'tags', 'ref', 'refs', 'flag',
                 'when', 'field', 'order')),
    is_name   INTEGER NOT NULL CHECK (is_name IN (0, 1)),
    position  INTEGER NOT NULL,
    built_in  INTEGER NOT NULL CHECK (built_in IN (0, 1)),
    low       INTEGER,
    high      INTEGER,
    step      INTEGER,
    target    TEXT REFERENCES kind(id),
    each_way  INTEGER NOT NULL DEFAULT 0 CHECK (each_way IN (0, 1)),
    content   TEXT,
    ceiling   INTEGER NOT NULL DEFAULT 0 CHECK (ceiling IN (0, 1)),
    hidden    INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    start     ANY,
    deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1)),
    UNIQUE (kind_id, key),
    CHECK (is_name = 0 OR type = 'line'),
    CHECK ((type = 'dial') = (low IS NOT NULL AND high IS NOT NULL AND step IS NOT NULL)),
    CHECK (type <> 'dial' OR (low < high AND step > 0)),
    CHECK (target IS NULL OR type IN ('ref', 'refs')),
    CHECK (content IS NULL OR type = 'dial')
) STRICT;

-- Each kind has at most one field that names its objects.
CREATE UNIQUE INDEX field_names_kind ON field(kind_id) WHERE is_name = 1;

-- The words for one stretch of a dial, low to high inclusive.
CREATE TABLE band (
    field_id  TEXT NOT NULL REFERENCES field(id),
    low       INTEGER NOT NULL,
    high      INTEGER NOT NULL,
    words     TEXT NOT NULL,
    PRIMARY KEY (field_id, low),
    CHECK (low <= high)
) STRICT;

-- One option of a choice field. A removed option is hidden, so an object
-- that still holds it can say so.
CREATE TABLE choice (
    id        TEXT PRIMARY KEY,
    field_id  TEXT NOT NULL REFERENCES field(id),
    label     TEXT NOT NULL,
    position  INTEGER NOT NULL,
    deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1))
) STRICT;

-- One thing in the story. Deleting sets the flag; the row and its values
-- stay, so nothing is ever removed and a delete can always be undone.
-- locked: models and agents must leave it alone. (WORLD-007)
CREATE TABLE object (
    id        TEXT PRIMARY KEY,
    kind_id   TEXT NOT NULL REFERENCES kind(id),
    position  INTEGER NOT NULL,
    created   INTEGER NOT NULL,
    deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1)),
    locked    INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1))
) STRICT;

CREATE INDEX object_by_kind ON object(kind_id, position);

-- What one object holds for one field. No row means never set.
--   side: '' for most fields; 'ab' or 'ba' for a field held each way.
--   value: text for line, prose, when and tags (labels joined by ', ');
--          a whole number for dial, number, flag (0 or 1) and order; the
--          option's id for a choice; an object's id for a ref; ids joined
--          by single spaces for refs; a field's id for a field.
CREATE TABLE value (
    object_id TEXT NOT NULL REFERENCES object(id),
    field_id  TEXT NOT NULL REFERENCES field(id),
    side      TEXT NOT NULL DEFAULT '' CHECK (side IN ('', 'ab', 'ba')),
    value     ANY NOT NULL,
    PRIMARY KEY (object_id, field_id, side)
) STRICT;

-- A single field held static on a dynamic object: events cannot change it.
CREATE TABLE held (
    object_id TEXT NOT NULL REFERENCES object(id),
    field_id  TEXT NOT NULL REFERENCES field(id),
    PRIMARY KEY (object_id, field_id)
) STRICT;

-- The history, a tree. Each change is one thing the author (or an agent,
-- or a run) did, made on the change that was current: its parent. Undo
-- goes to the parent; redo to the child visited last. Nothing is removed.
--   seq:     orders the changes as they were made, on this copy.
--   id:      the change's identity across copies.
--   label:   the change in a few words, as the screen reports it.
--   visited: rises each time the change becomes the current one, so redo
--            knows which branch was last walked.
CREATE TABLE change (
    seq       INTEGER PRIMARY KEY,
    id        TEXT NOT NULL UNIQUE,
    parent    INTEGER REFERENCES change(seq),
    at        INTEGER NOT NULL,
    who       TEXT NOT NULL,
    label     TEXT NOT NULL,
    state     TEXT NOT NULL CHECK (state IN ('applied', 'undone')),
    visited   INTEGER NOT NULL,
    decided   TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX change_by_parent ON change(parent);

-- Each move through the history: an undo, a redo, a revert, a step to
-- another branch. Who moved it and why, and the change the story stood
-- at before and after (0 for the story as it was made). A move changes
-- no row of `change`, so without this a revert would leave no trace.
CREATE TABLE move (
    seq       INTEGER PRIMARY KEY,
    at        INTEGER NOT NULL,
    actor     TEXT NOT NULL,
    message   TEXT NOT NULL,
    left_at   INTEGER NOT NULL,
    reached   INTEGER NOT NULL,
    -- The newest change there was when the move was made: what places it
    -- among the changes, which a time to the second cannot.
    newest    INTEGER NOT NULL DEFAULT 0
) STRICT;

-- The edits one change is made of, in the order they were made.
--   add, delete:  an object shown or hidden (add: field and after hold its name).
--   set:          one value, from before to after.
--   hold:         a field held static on one object, or let go (0 or 1).
--   lock:         an object locked or unlocked (0 or 1).
--   kind, field, choice: a kind, field or option added or taken away
--                 (before and after are 1 for shown, 0 for hidden).
--   define:       a field's definition rewritten: label, hint, range,
--                 bands and options, as text (see store::define); or a
--                 kind's two names.
-- object_id is the object for add, delete, set, hold and lock; the kind,
-- field or option for kind, field and choice; and the kind for define,
-- with field_id the field, or NULL when it was the kind's names.
CREATE TABLE edit (
    change_seq INTEGER NOT NULL REFERENCES change(seq),
    n          INTEGER NOT NULL,
    what       TEXT NOT NULL CHECK (what IN
                 ('add', 'delete', 'set', 'hold', 'lock', 'kind', 'field', 'choice', 'define')),
    object_id  TEXT NOT NULL,
    field_id   TEXT,
    side       TEXT NOT NULL DEFAULT '',
    before     ANY,
    after      ANY,
    PRIMARY KEY (change_seq, n)
) STRICT;

-- A scene's prose, one row per version. Versions are never changed or
-- removed (D-014); which one is current is the scene's `current` value,
-- so undo reaches it like any other change.
--   writer:   author, model or agent; name says which model or agent.
--   brief:    the scene's brief when the version was made, word for word:
--             what a model or agent was given, and for the author's own
--             what they would have been ('' if made before briefs were).
--   fingerprint: of the brief, to tell when a scene has gone stale.
--   based_on: the version this one was made from, if any.
--   cost:     what it cost, in millionths of a dollar.
-- The prose and the brief come last: SQLite reads a row's columns in
-- order, so a long text before the others would be read through to list
-- versions without their prose.
CREATE TABLE version (
    id            TEXT PRIMARY KEY,
    scene_id      TEXT NOT NULL REFERENCES object(id),
    number        INTEGER NOT NULL,
    writer        TEXT NOT NULL CHECK (writer IN ('author', 'model', 'agent')),
    name          TEXT NOT NULL,
    made          INTEGER NOT NULL,
    state_version INTEGER NOT NULL,
    fingerprint   TEXT NOT NULL,
    based_on      TEXT,
    words         INTEGER NOT NULL,
    tokens_in     INTEGER NOT NULL DEFAULT 0,
    tokens_out    INTEGER NOT NULL DEFAULT 0,
    cost          INTEGER NOT NULL DEFAULT 0,
    text          TEXT NOT NULL,
    brief         TEXT NOT NULL,
    model         TEXT NOT NULL DEFAULT '',
    profile       TEXT NOT NULL DEFAULT '',
    actor         TEXT NOT NULL DEFAULT '',
    UNIQUE (scene_id, number)
) STRICT;

-- Numbered versions of the whole state (D-029). Each stores only what
-- changed since the version before, which is enough to rebuild it exactly.
--   head: the change that was current when it was made (0: none yet).
CREATE TABLE state_version (
    number    INTEGER PRIMARY KEY,
    label     TEXT NOT NULL,
    made      INTEGER NOT NULL,
    who       TEXT NOT NULL,
    head      INTEGER NOT NULL
) STRICT;

-- One difference from the version before.
--   what: value (object, field, side: the value, NULL for cleared),
--         object (1 shown, 0 hidden), held (1 held static, 0 not).
CREATE TABLE state_delta (
    number    INTEGER NOT NULL REFERENCES state_version(number),
    what      TEXT NOT NULL CHECK (what IN ('value', 'object', 'held')),
    object_id TEXT NOT NULL,
    field_id  TEXT NOT NULL DEFAULT '',
    side      TEXT NOT NULL DEFAULT '',
    value     ANY,
    PRIMARY KEY (number, what, object_id, field_id, side)
) STRICT;

-- Numbered versions of the whole book (D-029): for each scene, the
-- version the book had of it. cost in millionths of a dollar.
CREATE TABLE draft (
    number        INTEGER PRIMARY KEY,
    label         TEXT NOT NULL,
    made          INTEGER NOT NULL,
    state_version INTEGER NOT NULL,
    words         INTEGER NOT NULL,
    cost          INTEGER NOT NULL
) STRICT;

CREATE TABLE draft_scene (
    draft      INTEGER NOT NULL REFERENCES draft(number),
    scene_id   TEXT NOT NULL REFERENCES object(id),
    version_id TEXT NOT NULL REFERENCES version(id),
    PRIMARY KEY (draft, scene_id)
) STRICT;

-- Changes an agent or a run proposes, waiting for the author (D-017).
-- When applied they become an ordinary change, made by `who`.
--   state: waiting, applied, rejected.
CREATE TABLE proposal (
    seq        INTEGER PRIMARY KEY,
    id         TEXT NOT NULL UNIQUE,
    at         INTEGER NOT NULL,
    who        TEXT NOT NULL,
    label      TEXT NOT NULL,
    state      TEXT NOT NULL CHECK (state IN ('waiting', 'applied', 'rejected')),
    change_seq INTEGER REFERENCES change(seq),
    actor      TEXT NOT NULL DEFAULT '',
    model      TEXT NOT NULL DEFAULT '',
    profile    TEXT NOT NULL DEFAULT '',
    scene      TEXT NOT NULL DEFAULT ''
) STRICT;

-- The edits a proposal would make, in the shape of `edit`, but for one
-- thing: an add's field_id holds the kind of the object it adds.
CREATE TABLE proposal_edit (
    proposal_seq INTEGER NOT NULL REFERENCES proposal(seq),
    n            INTEGER NOT NULL,
    what         TEXT NOT NULL CHECK (what IN ('add', 'delete', 'set')),
    object_id    TEXT NOT NULL,
    field_id     TEXT,
    side         TEXT NOT NULL DEFAULT '',
    before       ANY,
    after        ANY,
    PRIMARY KEY (proposal_seq, n)
) STRICT;

-- A model run (M3): a list of steps, saved as it goes so it can resume.
--   scope: book, stale or premise, or scene, chapter or part and an id.
--   state: running, stopped, done, failed; planned is allowed, unused.
--   limits and spending in tokens and millionths of a dollar.
CREATE TABLE run (
    seq          INTEGER PRIMARY KEY,
    id           TEXT NOT NULL UNIQUE,
    started      INTEGER NOT NULL,
    model        TEXT NOT NULL,
    scope        TEXT NOT NULL,
    state        TEXT NOT NULL CHECK (state IN ('planned', 'running', 'stopped', 'done', 'failed')),
    limit_tokens INTEGER NOT NULL,
    limit_cost   INTEGER NOT NULL,
    tokens_in    INTEGER NOT NULL DEFAULT 0,
    tokens_out   INTEGER NOT NULL DEFAULT 0,
    cost         INTEGER NOT NULL DEFAULT 0,
    estimate     INTEGER NOT NULL DEFAULT 0,
    note         TEXT NOT NULL DEFAULT '',
    model_id     TEXT NOT NULL DEFAULT '',
    actor        TEXT NOT NULL DEFAULT ''
) STRICT;

-- One step of a run: draft, revise, seam, keep, extract or check one
-- scene, or outline the story from its premise.
--   state: waiting, done, failed, stopped (by the author or the run's
--          limit, in the middle of the answer), skipped.
--   batch: NULL for a step asked on its own; '' for one to go in a
--          vendor's batch, and the batch's id once it has gone.
CREATE TABLE run_step (
    run_seq    INTEGER NOT NULL REFERENCES run(seq),
    n          INTEGER NOT NULL,
    job        TEXT NOT NULL,
    scene_id   TEXT NOT NULL,
    model      TEXT NOT NULL,
    state      TEXT NOT NULL CHECK (state IN ('waiting', 'done', 'failed', 'stopped', 'skipped')),
    tokens_in  INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0,
    cost       INTEGER NOT NULL DEFAULT 0,
    version_id TEXT,
    note       TEXT NOT NULL DEFAULT '',
    batch      TEXT,
    PRIMARY KEY (run_seq, n)
) STRICT;

-- Facts about the file itself: the story's own id, what made it, and
-- `head`, the change that is current (0 before the first).
CREATE TABLE meta (
    key       TEXT PRIMARY KEY,
    value     TEXT NOT NULL
) STRICT;
";
