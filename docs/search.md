# Search syntax

LiteExplorer searches in two places. Both share the same query parser: name words, quotes,
wildcards and filters, including the Everything-style path, exclusion, OR and regular-expression
filters described below. The instant overlay presents them with one-click examples and chips.

- **Search this PC, or a folder, in a tab**: `Ctrl+K` opens the whole-computer search in the active
  tab; `Ctrl+F` filters the current folder and `Ctrl+Shift+F` its subfolders. The panel under the box
  picks the scope and the filters; `Tab` moves into it.
- **Instant overlay**: `Ctrl+E` opens the whole-computer overlay over the window. It is also opened
  by the magnifier quick-search button at the top of the collapsed **sidebar** (the icon rail;
  `Ctrl+B` collapses or expands the sidebar) and by the **command palette** (`Ctrl+Shift+P` →
  "Instant search (Everything)"). The overlay closes with `Esc`; it and the command palette are
  never open together.

Both read LiteExplorer's own file-name index built from the local drives (and the network drives
you added); neither is a connection to the separate Voidtools Everything program. The index covers
file and folder **names**; the whole-computer search does not read file contents, so `content:` is a
folder or subfolder filter only (see the table below).

## The instant overlay

Type in the overlay's box and results appear as you type. The chip row under the box restricts the
result kind with one click: **All**, **Files**, **Folders** and **.* regex**.

- **Results and the 100 limit.** The overlay shows at most **100** hits at a time. Exact name matches
  come first; similar names fill any room left. When the list reaches 100 the footer shows `+`
  beside the hit count, which means *more results exist than are shown*.
- **View all results with Tab.** Press `Tab`, or click the view-all button at the right of the chip
  row (labelled "View all in a tab (Tab)" in English and "在标签页查看全部 (Tab)" in Chinese), to
  hand the current query to the active tab's whole-computer search. That tab view is the normal
  "Search this PC" list, which lists up to 1,000 top exact matches (and separately up to 1,000
  similar names) instead of the overlay's 100; the overlay closes as the tab takes over.
- **Keys in the overlay.** `Up`/`Down` move the highlight, `Page Up`/`Page Down` move ten rows,
  `Enter` opens the item, `Ctrl+Enter` reveals it in its folder, `Shift+Enter` opens its folder in a
  split pane beside the current tab, `Ctrl+Shift+C` copies the selected full path, `Tab` views all
  results in a tab and `Esc` closes. A double-click opens an item too.
- **Index states.** The footer reports the index status from the search service and is clickable to
  open **Settings › Search**: it shows preparing or building (with the item count so far), or the
  indexed counts once ready, plus the query time in milliseconds and a USN-live indicator ("USN
  live" in English) when the background search service is keeping the index current. While the
  first index is not ready yet, the footer shows that preparing/building state and, once you type,
  the empty state shows the building message while results refresh as indexing proceeds. A "not
  enabled" empty-state message exists for the case where no search service is available to the
  overlay; this page does not promise a specific message for every way whole-computer search can
  be switched off. To check or change the current state, read the footer or click it to open
  **Settings › Search**.

### `path:` and `!path:`: full-path filters

`path:` and `!path:` test the item's **complete path** — drive, every folder above it and its own
name — not just the name.

| Filter | Example | Meaning |
| --- | --- | --- |
| `path:` | `path:downloads` | Keep only items whose full path contains `downloads` |
| `!path:` | `!path:tmp` | Remove every item whose full path contains `tmp` |

- **Case and slashes do not matter.** `path:` and `!path:` ignore letter case, and `/` and `\` are
  treated as the same separator: `path:downloads`, `path:Downloads` and `path:Downloads/2026` all
  work, and `path:C:/work/reports` matches `C:\work\reports\…`.
- **Substring, not a folder picker.** `path:` matches anywhere in the full path. `path:downloads`
  finds `C:\Users\me\Downloads\report.pdf` and also `D:\Backups\downloads-2026\notes.txt`.
  `!path:tmp` drops any item whose full path contains `tmp`, so `C:\downloads\tmp` and everything
  below it (for example `C:\downloads\tmp\report.pdf`) are all excluded. Quote a value with spaces
  or punctuation that would split the term: `path:"my work"`.
- **Several path filters combine with AND.** `path:work path:2026` keeps only items whose full path
  contains both. Positive `path:` filters are checked against the item's current full path after a
  move or rename, so a folder moved into the requested path is found and one moved out is not.
- **Corrected example: `path:downloads !path:tmp`.** This keeps what is under `downloads` while
  excluding the `tmp` folder and everything inside it: `C:\downloads\report.pdf` is listed,
  `C:\downloads\tmp\report.pdf` is not. The earlier example `path:downloads !tmp` was misleading —
  see [`!word` and `!path:`](#word-and-path) below.

<a id="word-and-path"></a>

### `!` exclusions: by name versus by path

A leading `!` excludes. What it excludes depends on what follows it:

| Form | Example | What is excluded |
| --- | --- | --- |
| `!word` (no `path:`) | `!tmp`, `!draft` | Items whose **own name** contains the text, ignoring case. It does **not** look at folders above the item |
| `!*.ext` | `!*.log` | Items whose own name matches the wildcard (`*` any run of characters, `?` one) |
| `!ext:` | `!ext:tmp;bak` | Files with those extensions |
| `!path:` | `!path:tmp` | Every item whose **full path** contains the text — the folder itself and everything under it |

This is the difference behind the corrected example:

- `path:downloads !tmp` is **not** the same as `path:downloads !path:tmp`. The first only drops items
  whose own name contains `tmp`. `C:\downloads\tmp\report.pdf` has the name `report.pdf`, which does
  not contain `tmp`, so `path:downloads !tmp` still lists it.
- `path:downloads !path:tmp` checks the whole path of every item. `C:\downloads\tmp` and
  `C:\downloads\tmp\report.pdf` both have `tmp` in their full path, so both are excluded, while
  `C:\downloads\report.pdf` stays.
- Use `!word` to hide names you do not want (`report !draft`); use `!path:` to cut out a folder and
  its whole subtree. Exclusions always apply to the whole query, whatever other terms are present.

### `|`: OR groups, and how terms combine

- **AND between terms.** Terms separated by spaces must all pass. Quotes keep spaces inside one
  term: `path:"my work" report`.
- **OR inside a group.** A `|` joins alternatives into one OR group; spaces around `|` are optional.
  `report | invoice` keeps items whose name contains either word. `a|b` is the same.
- **Extension OR.** When every branch is an extension pattern (`*.png`, `*.jpg`, `ext:pdf`), the
  group becomes an extension filter and matches any of them: `*.png | *.jpg` lists PNG and JPG files
  alike. This is the fast form, and the one shown on the overlay's example row.
- **Grouping and priority.** An OR group is evaluated as one unit before the AND between groups:
  `ext:pdf report | invoice` means `ext:pdf` AND (`report` OR `invoice`). `report | summary !draft`
  means (`report` OR `summary`) AND NOT a name containing `draft`. Two groups, such as
  `*.png | *.jpg` and `2026 | 2027`, must each match.
- **`|` joins names or extensions, not filters.** `path:`, `!path:`, `regex:`, `size:`, `dm:` and
  other `key:value` filters are separate terms joined by AND; they cannot be placed on either side
  of a `|` to mean "either filter". Put `|` between name words or extension patterns and write
  filters beside the group. A `|` inside double quotes is an ordinary character.

### `regex:`: regular expressions

- `regex:pattern` keeps items whose **name** matches the regular expression; it does not test the
  folder part of the path (use `path:` for that).
- **Case.** Matching is case-insensitive by default. Use an inline flag when you need otherwise:
  `regex:(?-i:README)` matches `README` but not `readme`.
- **Syntax.** It uses Rust's `regex` syntax: character classes, `^`/`$` anchors, `\d`, `\w`,
  repetitions and inline flags such as `(?-i:...)` to switch case sensitivity for part of a
  pattern. Look-around and back-references are not supported. Quote a pattern that contains
  spaces: `regex:"^report \d{4}"`.
- **When typing or invalid.** A bare `regex:` with nothing after it is treated as a placeholder and
  does not fail. If the expression is incomplete or invalid, the overlay returns no hits and shows
  the error message asking you to check brackets and escape characters; nothing panics or hangs.
  The overlay's `.* regex` chip turns the whole box into `regex:<text>` (quoted when it contains
  spaces) when the text does not already contain a `regex:` term.

## Shared filters

The main search box and the instant overlay both accept the following typed filters, combined with
each other and with name words. In the main search box, a filter typed with a trailing space becomes
a token; `Backspace` at the start of the box removes the last token.

| Filter | Example | Meaning |
| --- | --- | --- |
| `type:` | `type:image;video`, `type:folder` | Kind of file: folder, document, image, audio, video, archive, code, app |
| `ext:` or `*.` | `ext:pdf;docx`, `*.png` | File extension |
| `size:` | `size:>10mb`, `size:1mb..10mb`, `size:large` | File size (`empty`, `tiny`, `small`, `medium`, `large`, `huge`, `gigantic` as in Everything) |
| `dm:` | `dm:today`, `dm:7d`, `dm:2026-11`, `dm:>2026-01-01` | Date modified: a keyword, the last N hours/days/weeks, or a date range |
| `tag:` | `tag:work`, `tag:work,later`, `tag:"to do"` | Has any of these tags; `tag:work tag:later` has both (main search box) |
| `file:` / `folder:` | `folder: photos` | Only files or only folders |
| `folder\name` | `docs\report` | Name inside a folder whose name matches `docs` |
| `content:` | `content:"due date"` | Text inside files, including PDF and Office documents (this folder and subfolders only) |

Wildcards work as in File Explorer, in every scope: `*` stands for any run of characters (or none)
and `?` for exactly one, and the pattern covers the whole name, in any case. `report*` finds names
that start with "report", `a*b` names that start with "a" and end with "b", `*.png` every PNG, and
`*.*` everything (also names without a dot).

With filters but no name (`ext:pdf dm:7d`), results are listed newest first. Date keywords also work
in the interface language (今天, 本周, 本週…). On the whole computer, what you open often ranks higher;
turn it off or clear it in Settings › Search.

## Overlay and tab search compared

| | Instant overlay (`Ctrl+E`) | Search this PC in a tab (`Ctrl+K`, or `Tab` from the overlay) |
| --- | --- | --- |
| Opens | Over the current window, from anywhere in the main window | In the active tab, replacing its file list with results |
| Box and chips | Everything-style box; All / Files / Folders / .* regex chips | Folder search box with its scope and filter panel |
| Filters | Names, wildcards, `ext:`, `type:`, `size:`, `dm:`, `file:`, `folder:`, `!` exclusions, `|` OR groups, `path:`, `!path:`, `regex:` | The same syntax and filters, plus `content:` inside a folder or its subfolders and `tag:` |
| Result limit | **100** hits shown, exact names first and similar names for any room left; `+` in the footer marks more | Up to 1,000 top exact matches (and separately up to 1,000 similar names); the counter says so when capped |
| Results list | Compact overlay list with name, folder, size and date | The normal file list, with Details view for results, in-place rename and saved searches per tab |
| Taking results elsewhere | `Enter` open, `Ctrl+Enter` reveal, `Shift+Enter` split, `Ctrl+Shift+C` copy path, `Tab` view all in a tab | Works like any file list; `Shift+Enter` goes to the containing folder from results |

A tab remembers its search across tabs, saved workspaces and reopened tabs; the overlay is a
short-lived launcher and keeps no search of its own.
