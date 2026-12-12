# Books

`:export` writes the book out of storypnt: as Markdown, plain text, a page
for a browser, an ebook for any store or for Kindle, or a manuscript to
send to agents and editors. This page covers each format, the drafts every
export is made from, the publishing sheet, and `:authorship`, which records
who wrote the book.

## Exporting

In storypnt, `:export` alone writes the book as Markdown beside the story.
`:export FORMAT` names the format, `:export FILE` the place, and
`:export FORMAT FILE` both. A FILE that is not a full path is read from the
story's folder, and `~` is your home.

From the shell, `--format` and `--out` do the same, in any order, and `-f`
and `-o` are short for them:

```sh
storypnt export mybook.storypnt
storypnt export mybook.storypnt --format epub
storypnt export mybook.storypnt -f text -o book.txt
storypnt export mybook.storypnt --chapter "The Letter" -f docx
```

`--chapter NAME` or `--part NAME` writes that one alone, in any format,
from the same draft as the whole book. The file is named for its place in
the book, not its title: `mybook-draft-3-chapter-2.docx`.

| Format | Writes | Beside the story as |
|---|---|---|
| `markdown` or `md` | One Markdown file, for Pandoc and other programs. | `mybook-draft-3.md` |
| `chapters` | A folder with a Markdown file for each chapter. | `mybook-draft-3`, a folder |
| `text` or `txt` | Plain text. | `mybook-draft-3.txt` |
| `html` or `htm` | One HTML file with its style inside, to read in a browser. | `mybook-draft-3.html` |
| `epub` | An EPUB 3 ebook for any reader or store. | `mybook-draft-3.epub` |
| `kindle` or `kdp` | The EPUB that Kindle Direct Publishing takes. | `mybook-draft-3-kindle.epub` |
| `docx` or `word` | A manuscript in standard manuscript format. | `mybook-draft-3.docx` |
| `pdf` or `pdf:6x9` | A PDF for print, at a trim size, set by typst. | `mybook-draft-3.pdf` |
| `typst` or `typst:6x9` | The Typst source of that PDF, to set elsewhere. | `mybook-draft-3.typ` |

A format's name is read in any case. With no format named, it follows the
ending of the file you name (`.md`, `.markdown`, `.txt`, `.text`, `.html`,
`.htm`, `.epub`, `.docx`, `.pdf` or `.typ`), or else it is Markdown. A
name storypnt does not know is refused: "there is no format called rtf:
say markdown, chapters, text, html, epub, kindle, docx, pdf or typst".

From the shell, `--format bible` writes the story bible instead of the
book: one Markdown file of the world, every object under its kind with
what each of its fields holds, and the events in the order the book tells
them, beside the story as `mybook-bible.md`. It is notes to read or share,
not a draft, so it makes none.

A place that is a folder already there gets the book inside it, under its
usual name. For `chapters`, the place you name is the folder the chapter
files go in, made if it is not there. Any other place in a folder that is
not there is refused: "there is no folder … to write the book in".

Every format sets the book out the same way:

- The title comes first: the title on the story's sheet, or the file's name
  if it has none.
- Each part and each chapter is a heading. A part or chapter with no title
  is headed "Part 2" or "Chapter 3".
- Scenes are parted by a scene break, and a scene's own title is not
  printed.
- Scenes in no chapter come after the chapters, set apart by a break.
- Scenes with no prose yet are left out, and storypnt counts them: "2
  scenes with no prose yet are left out".

## Drafts and file names

Every export is of a numbered draft. It is the newest draft, if that holds
the book as it stands, the same version of every scene from the same
state; otherwise a draft is made for the export, labelled "exported as
EPUB" or the like. Exporting twice with no change between makes one draft.
storypnt says which: "made draft 3 and wrote it as EPUB to …", or "wrote
draft 3 as EPUB to …". [writing.md](writing.md) explains drafts and the
numbered states they name.

Each file carries its draft's stamp, as `draft 3 · state 5`: in the
metadata of a Markdown file, under the title in plain text and HTML, and in
the properties of an ebook or a manuscript. Any file can be traced to the
draft it came from, and `:drafts` lists it.

With no place named, the file goes beside the story, named for it and the
draft, so each new draft's file stands beside the last one's. The same
draft makes the same ebook or manuscript, byte for byte.

## What is never written over

storypnt writes over no file but a book it made itself, in the same format.
It refuses:

- a folder
- a story, or any other SQLite database: "… is a database, perhaps a story;
  storypnt will not write over it"
- any file it did not make in the same format: "… is there already and is
  not a file storypnt made like this one; storypnt will not write over it"

The place is checked before a draft is made, so a refused export leaves no
draft behind. For `chapters`, every file is checked before any is written,
and other files in the folder, such as your notes, are left alone. Each
file is written beside its place and then moved in, so nothing ever reads
half of one.

## Typography

Quotation marks, apostrophes and dashes are set as the book goes out, in
its language, in every format but Markdown and chapters, which keep the
text as you typed it for a program such as Pandoc to set. Nothing changes
in the story itself. Only what a typewriter could not type is changed: a
curly quote, a dash or an ellipsis you typed yourself is left as it is.

| Language | Quotation marks | Inside a quotation |
|---|---|---|
| German | „ “ | ‚ ‘ |
| French | « » with a narrow space inside them | “ ” |
| Spanish, Italian, Portuguese, Catalan | « » | “ ” |
| Swedish, Finnish | ” ” | ’ ’ |
| Danish | » « | › ‹ |
| Norwegian | « » | ‘ ’ |
| Polish | „ ” | ‚ ’ |
| English, Dutch, and any other | “ ” | ‘ ’ |

- A straight apostrophe curls: don't becomes don’t. So does one that
  starts a word with a letter dropped, such as 'tis, 'em, 'cause or 'round,
  or a year, as in '90s, rather than opening a quotation.
- Two or three hyphens become a dash (—), a hyphen with a space each side
  an en dash (–), and three stops an ellipsis (…). A range such as
  1914-1918 is left as it is.
- In French, a space typed before ; : ! or ? becomes a narrow one that does
  not break.
- A quotation left open at the end of a paragraph does not run into the
  next.

The language comes from `spelling` on the story's sheet, written in words,
as English (UK), or as a tag, as en-GB. In words, storypnt knows English,
with UK, US, Canada, Australia, New Zealand, Ireland, India or South Africa;
French, with Canada; Portuguese, with Brazil; Spanish, with Mexico or Latin
America; and German, Italian, Dutch, Swedish, Danish, Norwegian, Finnish,
Polish and Catalan, in English or in their own words, as Deutsch or
Français. A tag may be written with an underscore, as en_US. A country
alone, in capitals, is that country's English: UK or GB, US or USA, CA,
AU, NZ, IE, IN or ZA; in small letters, `uk` and `ca` stay the tags of
Ukrainian and Catalan. Some checks
of a draft read the prose as English, and run only when the spelling
names English or nothing (see [writing.md](writing.md)).

The same language goes into an ebook's details, HTML's `lang`, the
Markdown's metadata, and the choice of paper for a manuscript.

## The publishing sheet

Under Publishing, at the foot of the World list, is the sheet of what the
book carries besides its text. No brief or model is ever sent it, and an
agent is never shown the contact block.

| Field | What it holds | Where it goes |
|---|---|---|
| author | The name the book is published under: yours, or a pen name. | Markdown, HTML, the ebook's title page, details and plain cover, and the manuscript's byline and properties. |
| subtitle | A line beneath the title. | Markdown, and the ebook's title page and details. |
| contributors | Anyone else credited, a line each, with what they did after a comma: Ana Ruiz, translator. | The ebook's title page and details. |
| series | The series the book belongs to. | Markdown, and the ebook's details. |
| number in series | Its place in the series. | Markdown, and the ebook's details. |
| description | The words a store shows beside the book. | Markdown, HTML, the ebook's details, and the manuscript's properties. |
| publisher | Who publishes it: you, your imprint, or a press. | Markdown, and the ebook's title page and details. |
| ebook ISBN | The ebook's own ISBN, if it has one. | The ebook's notices, and its identifier when the check digit is right. |
| print ISBN | The printed book's ISBN, if it has one. | Kept on the sheet: no format uses it yet. |
| categories | Where stores shelve it: BISAC or Thema codes, or plain words. | Markdown, the ebook's details, and the manuscript's properties. |
| keywords | Words a reader might search a store for. | Markdown, HTML, the ebook's details, and the manuscript's properties. |
| rights | The copyright line: © 2027 Ana Ruiz. | Markdown, and the ebook's notices and details. |
| use of AI | What models wrote or changed, in your words, for stores and readers. | The ebook's notices. |
| dedication | Words for the page after the title. | The ebook's dedication page. |
| acknowledgements | Thanks, at the back of the book. | The ebook's back. |
| about the author | A few lines about you, at the back. | The ebook's back. |
| content notes | At the front, at the back, or not at all. | Where an ebook lists its content notes. |
| contact | Your legal name, address, phone and email. | The manuscript's first page. |

Categories and keywords are parted by commas. In the ebook's details, a
contributor's role is given in the code stores read when it is a common
one: author or co-author, translator, illustrator, editor, cover designer,
foreword or introduction, afterword, narrator, photographer, or designer,
and a few other ways of saying these, such as "translated by". Any other
role is credited without a code. The title page shows each contributor
with what they did, as "Ana Ruiz, translator".

## Ebooks

`:export epub` writes an EPUB 3 for any reader, and for Kobo, Apple, Google
Play and the distributors. `:export kindle` writes the one Kindle Direct
Publishing takes. Each part and each chapter is a page of its own, and the
pages come in this order, each left out when there is nothing to put on it:

1. The cover, except in the Kindle book.
2. The title page: the title, the subtitle, the author, each contributor
   with what they did, and the publisher.
3. The notices, headed Copyright: the rights line, the ebook ISBN, the use
   of AI, and a line saying the content notes are at the back, when they
   are.
4. The dedication.
5. The content notes, when they are at the front.
6. A page for each part, and one for each chapter.
7. Acknowledgements.
8. About the author.
9. The content notes, when they are at the back.

A list of contents comes after the dedication when there are two or more
parts or chapters to choose from. The words storypnt puts on pages itself,
such as Contents and Content notes, are English for now.

The ebook's details carry the title and subtitle, the author and
contributors, the publisher, description and rights, the categories and
keywords as subjects, the series and number, the date the draft was made,
and the stamp. Its identifier is the ebook ISBN when the check digit is
right; otherwise it is a UUID that stays the same at every export of the
story, and storypnt names an ISBN that does not check, so you can mend it.
Its language comes from the story's spelling. When that names no language
storypnt knows, the ebook is marked und, undetermined, and storypnt asks
you to set the spelling.

The details also say what a reader's software needs to know about
accessibility: the book is text, read in the order the story is told, with
a heading for each part and chapter and a list of contents, and nothing in
it moves, flashes or makes a sound. An NCX is kept beside the contents for
readers that know only EPUB 2.

The style sheet sets as little as it can, so each reader's own font, size,
margins and colours hold. The first paragraph of a chapter, and the one
after a break, a quoted block or verse, is set flush.

Before it writes an ebook, storypnt checks its structure as epubcheck would.
A book that fails is not written, and the error says the fault is
storypnt's: "storypnt made an EPUB that is not right, so it was not
written: …".

## The cover

Put a JPEG or PNG beside the story, named for it: `mybook-cover.jpg`,
`mybook-cover.jpeg` or `mybook-cover.png` beside `mybook.storypnt`, with the
ending in capitals if you like. storypnt uses the image as it is: each
store says what size it wants, and takes the cover for its shop window
apart from the book. An image there that is not a JPEG or a PNG stops the
export before a draft is made. With no image, the cover is plain: the title
and the author's name. storypnt says which: "its cover is mybook-cover.jpg",
or "there is no cover image beside the story (…), so the cover is plain".

## Kindle

`:export kindle` makes the same book as `:export epub`, named
`mybook-draft-3-kindle.epub` so the two stand side by side, with three
differences for Kindle Direct Publishing:

- The cover is carried in the package only, not on a page of its own as
  well, where it may show twice.
- With no cover image beside the story there is none, since KDP adds the
  cover you upload.
- Only the spaces a Kindle shows are used. A narrow space or a figure space
  becomes a space that does not break, any other unusual space an ordinary
  one, and a space of no width is dropped.

## Content notes in an ebook

The `content notes` field of the publishing sheet says where an ebook lists
the book's content notes: at the front, before the text; at the back, after
it, with a line in the notices pointing there; or not at all. Left unset,
it is not at all.

The page lists each topic once, in alphabetical order, with how far the
book goes with it at most (only mentioned, on the page, or in detail) and a
link to each chapter it is in. Only notes on scenes and events that the
book sets out count, so a note on a scene with no prose yet waits until the
scene has some. [writing.md](writing.md) explains topics and content notes.

## Manuscripts

`:export docx` writes the book as a Word document in standard manuscript
format, ready to send to an agent, an editor or a magazine.

- Times New Roman at 12 points, black, double-spaced, with an inch of
  margin all round and the right edge ragged.
- Each paragraph's first line is indented half an inch, the one after a
  heading or a break too. Where the guides disagree, storypnt follows
  Shunn's.
- `#` alone on a line, centred, between scenes, and END after the text.
- Italics stay italics. Quoted blocks and verse are indented half an inch,
  and verse keeps its lines.
- At the top right of every page but the first is the running head: your
  surname, a word or two of the title, and the page number, as
  `Castellan / Salt Stair / 12`.

The first page has:

- your contact block from the publishing sheet, at the top left,
  single-spaced: your legal name, address, phone and email, a line each;
- the length at the top right, rounded as the guides round it: exact under
  100 words, to the hundred under 17,500, to the five hundred up to 40,000,
  and to the thousand above that, as "about 81,000 words";
- the title, and "by" and the author under it, about five-twelfths of the
  way down. The author is the publishing sheet's, or else the first line of
  the contact block.

A book with parts or chapters is laid out as a novel. The first page stands
alone as its title page, the pages are numbered from the first page of
text, and each part and chapter opens a new page with its heading set
about a third down the page. Parts and chapters are set in Word's heading
styles. A book with neither is laid out as a short story, its text
starting on the first page below the byline.

The surname in the running head is the last word of the contact block's
first line, or else of the author's name. The title's words are those
before any colon or dash, less a leading The, A or An, and only the first
two of a title longer than three words: "The Salt Stair: a novel" gives
Salt Stair, and "A Long Way Down to the River" gives Long Way.

The paper is Letter when the story's spelling names no language, or plain
English with no country, or a country that uses Letter: the United States,
Canada, Mexico, the Philippines, Chile, Colombia, Venezuela, or Latin
America. Everywhere else it is A4, as for English (UK) or French.

A manuscript leaves out what the sheet adds to a printed book: the
dedication, the notices and the matter at the back. Its document properties
name the title, the author, the description, the keywords, the categories,
the language and the draft. storypnt tells you when the sheet has no
contact block, or names no author for the running head. The words storypnt
adds itself, "by", "words" and END, are English for now. Like an ebook, a
manuscript is checked before it is written, and none that fails is.

## Print

`:export pdf` writes the book as a PDF to send to a printer: Kindle Direct
Publishing's paperbacks, IngramSpark, or one near you. storypnt does not
set type itself. It writes the book as Typst source, and
[typst](https://typst.app), which you install, sets it. Without typst,
storypnt says so in one sentence and writes nothing; `:export typst`
writes the source instead, to set on another machine or to change by hand
first, with `typst compile --ignore-system-fonts`.

The trim size follows the format's name after a colon, `:export pdf:6x9`:

| Name | Trim | Type |
|---|---|---|
| `5x8` | 5 × 8 in | 10.5 pt |
| `5.25x8` | 5.25 × 8 in | 10.5 pt |
| `5.5x8.5` | 5.5 × 8.5 in, the usual for a novel, and the size with no name | 11 pt |
| `6x9` | 6 × 9 in | 11.5 pt |
| `a5` | A5, 148 × 210 mm | 11 pt |
| `b` | B-format, 129 × 198 mm, the British paperback | 10.5 pt |

- The type is Libertinus Serif, a book face typst carries inside itself.
  storypnt tells typst to use no font from your system, so the same draft
  gives the same pages on every machine, and the font is embedded in the
  PDF, as printers ask. A typst built without its own fonts would set
  pages with no type; storypnt reads the PDF for the font before it keeps
  it, and if it is not there, writes nothing and says so.
- Libertinus Serif has Latin, Greek, Cyrillic and Hebrew letters, and no
  others. A book with letters of another script, such as Chinese or
  Arabic, is refused before typst runs, naming the script: export the
  format `typst` and set it with a font that has them.
- typst works in a folder of its own in your system's temporary folder,
  removed when it ends. If storypnt is killed while typst runs, the folder
  is left; the next PDF export removes any such folder an hour old.
- The margin on the inside is 0.875 in, which Kindle Direct Publishing
  asks of its thickest books, so the gutter is wide enough however long
  the book; the other margins are 0.5 in, with room above and below for
  the running head and the page number. There is no bleed and there are
  no crop marks.
- A title page comes first, then the rights, how AI was used and the
  draft, from the publishing sheet, then the dedication. Each chapter
  starts on a new page, its name set well down from the top, with no
  running head. Running
  heads carry the author on the left and the title on the right.
- The number of pages is even, as a printer binds them.

The PDF is a plain PDF, which Kindle Direct Publishing takes. It is not
PDF/X, the kind IngramSpark recommends, since typst cannot make PDF/X; a
printer that requires it needs the PDF converted first, which storypnt
does not do. The cover is not part of it: a printed cover's size depends
on the page count and the paper, and the printer's own template is the
place to make it.

What storypnt hands typst is one file in a folder of its own, made for
the run where only you may enter, and removed when it is done, however it
ends. typst is told that folder is all it may read; the source imports no
package, so typst fetches nothing; and the book's words are written into
it as text that typst sets and never runs, whatever they say. typst gets
the environment every program storypnt starts gets, and three minutes to
set the book; a run that takes longer is stopped, and no PDF is written.

## Markdown for Pandoc

`:export` and `:export markdown` write the book as one Markdown file, and
`:export chapters` as a folder with a file for each chapter. Both keep the
text as you typed it, not typeset, for a program such as Pandoc to set in
formats storypnt does not make yet.

At the top of each file is a metadata block that Pandoc reads:

| Key | From |
|---|---|
| `title` | The story's title. |
| `subtitle`, `author`, `publisher`, `rights`, `description` | The publishing sheet. |
| `belongs-to-collection`, `group-position` | The series, and the number in it. |
| `subject`, `keywords` | The categories, and the keywords. |
| `lang` | The story's spelling, as a tag. |
| `storypnt` | The draft's stamp, as `draft 3 · state 5`. |

A part is a `#` heading, and a chapter is `##` in a part and `#` in none.
Scene breaks are `* * *`, emphasis is `*words*`, quoted blocks are `>`, and
verse is a line block of `|` lines, one to a stanza. What Markdown would
read as markup, such as a `-` that would start a list, is escaped, so it
stays text.

In `chapters`, the files are numbered in reading order and named for their
chapters, as `01-the-letter.md`, and each has its own metadata block. A
part's name heads the file of its first chapter, and scenes in no chapter
go in a file named for the book.

## Who wrote the book

`storypnt authorship` prints a record of who wrote the words of the book:
you, a model or an agent. It is what a store, a publisher or a copyright
office may ask you to say, and it is made so that you can answer them
truthfully.

```sh
storypnt authorship mybook.storypnt
storypnt authorship mybook.storypnt scene The stair gives way
storypnt authorship mybook.storypnt > authorship.txt
```

In storypnt, `:authorship` shows the record for the book in a box,
`:authorship scene` the one for the scene under the cursor in Draft, and
`:authorship scene NAME` the one for the scene of that name. A scene is
found by its own name or by the name of the event it tells, whatever the
capitals.

A scene's text grew through a line of versions, each kept while the one
before it was current. storypnt follows that line from the first version
and compares each version with the one before, word by word:

- The words a version put in are its writer's.
- The words it kept stay with whoever wrote them.
- The words it took out are no one's.
- A word whose stop has changed, as `dawn.` to `dawn,`, is a new word.
- Fewer than three words in a row kept by a model or an agent count as its
  own, since a sentence written afresh can share a "the" or a "she said"
  with the one it replaced.
- Only the versions the text grew from are counted. Any others are listed,
  marked as not in the text.

The record lists:

- the book's title, and how many scenes and words it has as it stands;
- each writer's words and share of the book, the most first: the author, a
  model by its id and vendor, as `model claude-opus-5-5 (Anthropic)`, and
  an agent by the name it gave;
- how many scenes are the author's alone, the author's changed by a model
  or an agent, a model's or an agent's draft changed by the author, a
  model's or an agent's alone, and without text;
- how the words are counted, as above;
- each scene in reading order: where its text came from, its words by
  writer, and every version of it with its date, writer and words, the
  version it was made from, and for a model's, the tokens it read and wrote
  and what it cost.

Nothing in the record makes a machine's part look smaller than it may be. A
share is never rounded down to nothing, nor up to all while someone else
wrote a word of it. A scene that began as a model's or an agent's draft is
named as one however little of that draft is left, even when you have
rewritten nearly every word. So when a store or a publisher asks what a
machine wrote, the record gives you an answer that does not understate it.
The lines are at most 72 characters wide, so the record reads the same in a
terminal, in the box, and in a file.

The publishing sheet's `use of AI` field is where you say it in your own
words, for the notices of an ebook.
