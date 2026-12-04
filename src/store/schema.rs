//! The tables of a story file, format 1.
//!
//! The format is meant to be read by other programs too, so it is kept plain:
//! every table is `STRICT`, which makes SQLite turn away a value of the wrong
//! type; settings are columns and rows rather than packed text; and every id
//! is random text.

/// The number stored in the file's `user_version`. It rises whenever these
/// tables change, and a file with a higher number is refused. (FILE-003)
pub const FORMAT: i32 = 1;

/// Stored in the file's `application_id`, so a story can be told from any
/// other SQLite database: the four letters `spnt`.
pub const APPLICATION_ID: i32 = 0x7370_6E74;

/// A new random id, made by SQLite itself. 64 random bits as 16 hex digits.
pub const NEW_ID: &str = "lower(hex(randomblob(8)))";

pub const TABLES: &str = "
-- A kind of thing the story holds: character, place.
CREATE TABLE kind (
    id        TEXT PRIMARY KEY,
    key       TEXT NOT NULL UNIQUE,
    label     TEXT NOT NULL,
    plural    TEXT NOT NULL,
    position  INTEGER NOT NULL,
    built_in  INTEGER NOT NULL CHECK (built_in IN (0, 1))
) STRICT;

-- An attribute every object of a kind has. low, high and step are set for a
-- dial and NULL otherwise.
CREATE TABLE field (
    id        TEXT PRIMARY KEY,
    kind_id   TEXT NOT NULL REFERENCES kind(id),
    key       TEXT NOT NULL,
    label     TEXT NOT NULL,
    hint      TEXT NOT NULL,
    type      TEXT NOT NULL CHECK (type IN ('line', 'dial', 'choice')),
    is_name   INTEGER NOT NULL CHECK (is_name IN (0, 1)),
    position  INTEGER NOT NULL,
    built_in  INTEGER NOT NULL CHECK (built_in IN (0, 1)),
    low       INTEGER,
    high      INTEGER,
    step      INTEGER,
    UNIQUE (kind_id, key),
    CHECK (is_name = 0 OR type = 'line'),
    CHECK ((type = 'dial') = (low IS NOT NULL AND high IS NOT NULL AND step IS NOT NULL)),
    CHECK (type <> 'dial' OR (low < high AND step > 0))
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

-- One option of a choice field.
CREATE TABLE choice (
    id        TEXT PRIMARY KEY,
    field_id  TEXT NOT NULL REFERENCES field(id),
    label     TEXT NOT NULL,
    position  INTEGER NOT NULL
) STRICT;

-- One thing in the story. Deleting sets the flag; the row and its values
-- stay, so nothing is ever removed and a delete can always be undone.
CREATE TABLE object (
    id        TEXT PRIMARY KEY,
    kind_id   TEXT NOT NULL REFERENCES kind(id),
    position  INTEGER NOT NULL,
    created   INTEGER NOT NULL,
    deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1))
) STRICT;

CREATE INDEX object_by_kind ON object(kind_id, position);

-- What one object holds for one field: text for a line, a whole number for a
-- dial, the id of a choice row for a choice. No row means never set.
CREATE TABLE value (
    object_id TEXT NOT NULL REFERENCES object(id),
    field_id  TEXT NOT NULL REFERENCES field(id),
    value     ANY NOT NULL,
    PRIMARY KEY (object_id, field_id)
) STRICT;

-- Every change ever made, oldest first. seq orders the log in this copy of
-- the story; id is the change's identity across copies.
--   what:  add (object made, field_id and after hold its name),
--          delete (object hidden), set (one value changed: before, after).
--   state: applied; undone (still there for redo); discarded (was undone,
--          and then a newer change closed off the way back to it).
CREATE TABLE change (
    seq       INTEGER PRIMARY KEY,
    id        TEXT NOT NULL UNIQUE,
    at        INTEGER NOT NULL,
    who       TEXT NOT NULL,
    what      TEXT NOT NULL CHECK (what IN ('add', 'delete', 'set')),
    object_id TEXT NOT NULL REFERENCES object(id),
    field_id  TEXT REFERENCES field(id),
    before    ANY,
    after     ANY,
    state     TEXT NOT NULL CHECK (state IN ('applied', 'undone', 'discarded'))
) STRICT;

CREATE INDEX change_undone ON change(seq) WHERE state = 'undone';

-- Facts about the file itself: the story's own id, what made it.
CREATE TABLE meta (
    key       TEXT PRIMARY KEY,
    value     TEXT NOT NULL
) STRICT;
";
