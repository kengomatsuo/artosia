# artosia-office

Reads a church's own office files with no PowerPoint or Word installed, no UI and no C
dependency (`zip` and `quick-xml` only). Both formats are zips of XML.

| Module | Reads | Gives |
| --- | --- | --- |
| `Pptx` | .pptx | slides in presentation order: title, paragraphs, tables, pictures with their place |
| `Docx` | .docx | paragraphs and tables in document order |
| `birthdays` | tables from either | `Vec<Birthday { name, day, month, year }>` (year 0 when unknown), `in_range`, `in_month`, `dedup` |
| `xlsx_table`, `csv_from_bytes` | .xlsx, .csv | the first sheet or the file as rows of cell text; a date held as a number comes out as `1990-01-05` |
| `guess`, `read` | rows of a table | which column is name, date, day, month or year (`Mapping`), and the people under a mapping |
| `to_announcements` | a read `Pptx` | `Vec<Draft { title, body, picture, .. }>` for Artosia's announcements |
| `Picture::drawable` | any picture | PNG or JPEG bytes Artosia can draw |
| `slides_as_pictures` | a .pptx, .ppt, .odp or a sibling | each visible slide as a PNG with its number, title and notes (`Exported { tool, slides }`), drawn by the installed PowerPoint, else LibreOffice; `Error::NoRenderer` when neither is installed |
| `Show` | the same files | the deck played by the installed PowerPoint, with its animations, films and sound |
| `redraw`, `classify` | a bulletin's tables | per table `Birthdays(Found)`, `Money { gifts: Vec<Gift>, printed_total }` or `Other`; a money table needs a header naming an amount and a giver or fund column; `parse_rupiah` reads `Rp 2.500.000`, `2.500.000,-`, `Rp2,500,000` |

```bash
cargo run -p artosia-office --example read -- bulletin.pptx birthdays.docx target/out
```

The example prints counts only (slides, rows, people per month), never text, so it is safe on a
real congregation's files.

## What is read

- **Slide order** comes from `ppt/presentation.xml` (`sldIdLst`) and its relationship file, never
  from `slideN.xml` numbering. Media and layouts are found through each slide's `.rels`.
- **Paragraphs**: runs (`a:r`) are joined, so a word split over several runs is one word. A soft
  break (`a:br`) becomes `\n`. Empty paragraphs are dropped. Footer, date and slide-number
  placeholders are dropped.
- **Reading order**: shapes whose tops fall in the upper half of the same shape read left to right,
  and such rows top to bottom. A placeholder with no box of its own takes its layout's box, then its master's. Shapes
  inside groups are placed through the group's transform. Shapes with no position keep their XML
  order, after the rest.
- **Tables** (`a:tbl`): rows of cell text; a merged cell leaves its continuation cells empty so
  columns stay aligned.
- **Pictures** (`p:pic`, including the preview picture of an embedded object such as a pasted
  spreadsheet): file name, bytes, detected format (by magic bytes), and the box as fractions of
  the slide.
- **docx**: `w:p` and `w:tbl` in the body, through content controls and links; tab is `\t`, break
  is `\n`, tracked deletions are left out.

## Birthdays

A date cell is a day plus a month in Indonesian or English (full and short forms), also `05/01`,
`5-1`, `1990-01-05` and `5 Jan 1990`. A four-digit year of birth is kept (0 when there is none or it is doubtful); no slide carries it. Day comes before month in numbers. A dot
is not a separator, so an amount like `10.5` is never a date. Typos survive when they are one
letter off a long month name and cannot mean another month (`Nopvember`); a five-digit year typo
is accepted and dropped. A row with a name and a date in one cell (`Name 12 Nov`) reads too, and a
bare day under a month heading in a docx takes the heading's month.

`Found` counts what it skipped: header rows (`headers`), rows with content but no name or date
(`unread`). Empty rows and rows holding only a number (unfilled slots) are skipped silently.

`from_*` does not remove repeats. Office lists often hold a person twice; call `dedup`.
`in_range` wraps over New Year and sorts from the start date onward (Dec 30 before Jan 2).

## Announcements

Artosia's announcements hold a title and lines. `to_announcements` makes one `Draft` per slide:

- title: the title placeholder; with none, a first text line of 60 characters or fewer; else empty
- body: paragraphs and tables in reading order, one line each; a table row is one line with its
  cells joined by a TAB (trailing empty cells trimmed)
- a slide with no text becomes a draft with its first picture

**Lost on purpose**: fonts, colours, sizes, bold, bullets and list levels, exact positions,
animations, transitions, backgrounds, shapes without text, charts and diagrams (counted in
`Slide::drawings`). Hidden slides make no draft, and notes are read into `Slide::notes`. A
picture on a slide that also has text is not carried (counted in `dropped_pictures`). To show a
deck exactly as drawn, use `slides_as_pictures`.

## EMF and WMF pictures (decision)

The bulletin's picture is an EMF (the preview of a pasted spreadsheet). Artosia draws PNG and
JPEG, so `Picture::drawable(width)` converts anything else.

**Chosen: GDI+ through Windows PowerShell** (`powershell.exe`, `System.Drawing`), in
`picture.rs`. It draws the metafile onto a white bitmap of the asked width and saves a PNG. It
needs nothing beyond the OS, adds no dependency and no `unsafe`, and uses the very fonts the
file names. Costs: a process start per picture (a few hundred ms, paid once at import) and
Windows only; on other systems it returns `ConvertError::UnsupportedPlatform`. The background is
white, not clear, so a QR code stays scannable. It also converts BMP, GIF and TIFF.

Tried and kept out: **`emf-core` 0.1.1** (MIT, pure Rust, EMF and EMF+ to SVG, falls back to
`wmf-core`) plus **`resvg`**. On the real file it got every line and all 40 text runs right, but
the text came out in a fallback serif because the metafile's font is looked up by name in
whatever fonts the machine has, and one label overflowed its cell. It works as a fallback for a
future macOS or Linux build; it adds a large dependency tree (resvg, fontdb, tiny-skia) and is
young ("some EMF records are not yet fully implemented", its README), so it is not in this
crate. Other pure-Rust names found: `emfsdk`, `betteroffice-metafile`; not tried.

Checked on the real file: the PNG shows a numbered table of budget lines with currency amounts
and a bold total row, on a faint spreadsheet grid.

## The slides as made (`slides_as_pictures`)

- **PowerPoint** (Windows): `export.ps1` opens an untitled copy with no window, writes each visible
  slide as a PNG and its title and notes beside it, and closes that copy alone. After a cancel or a
  stall, `tidy.ps1` closes the copy by its mark; a PowerPoint that does not answer is left running,
  because the person's unsaved work may be in it.
- **LibreOffice**: its picture export draws the first slide whatever page it is asked for
  (`SdGRFFilter::Export`; seen with 26.8: slide 3 asked for, slide 1 drawn). `single.rs` writes each
  slide as a file of its own, without what only the other slides use, and one run of `soffice`
  draws them all. .ppt and .odp are turned into .pptx first.

## A show in PowerPoint (`Show`)

One PowerShell process (`show.ps1`) holds the show. It takes `next`, `previous`, `goto 5`, `black 1`
and `end`, a line each, and says `starting <process>`, `ready`, `at 5`, `past end`, `past start`,
`failed` and `ended`. Measured with PowerPoint 2021: 1.5 to 7 s until the first slide, 10 to 90 ms
from an order to `at`. PowerPoint keeps "Use Presenter View" as the person's own choice, so it is
put back after the show starts. The `DisplayMonitor` value in the registry did not choose the
screen here, whenever it was set, so `artosia/src/slideshow.rs` moves the window.
LibreOffice Impress is not driven: it needs a second helper in LibreOffice's own Python.
