# Writing and search

## Panel languages

Rustle includes English and Persian. Set the language on the login screen or in
the sidebar. Your browser remembers the choice. Add a language by placing a
UTF-8 file such as `locales/de.json` under `RUSTLE_ROOT` and restarting Rustle.

```json
{
  "name": "Deutsch",
  "rtl": false,
  "messages": { "Posts": "Beiträge", "Pages": "Seiten", "Save": "Speichern" }
}
```

Use a two- or three-letter lowercase language code and set `rtl` for a right-to-left
language. Missing labels retain their built-in text. Copy the keys from
`plugins/admin/locales/fa.json` in the source tree. The panel language does
not translate articles or change the language set in SEO.

## Write

Open **Posts** or **Pages**. Choose a lowercase slug with hyphens, enter a title
and type in the first block. Use **+** or type `/` in an empty paragraph.
Choose a block or insert a pattern. The switch marked `<>` toggles Markdown.
The visual editor compiles from Rust to WebAssembly. A generated module starts
it. The regular HTML form remains usable for simple edits.

| Action | Shortcut |
| --- | --- |
| Bold, italic, underline | Ctrl/⌘ + B, I or U |
| Link selected text to a URL or uploaded file | Ctrl/⌘ + K |
| Remove link | Ctrl/⌘ + Shift + K |
| Add a block | Ctrl/⌘ + / |
| Search editor commands | Ctrl/⌘ + Alt + K |
| New paragraph or soft line break | Enter or Shift + Enter |
| Undo or redo block edits | Ctrl/⌘ + Z or Shift + Ctrl/⌘ + Z |
| Duplicate | Shift + Ctrl/⌘ + D |
| Move a block | Shift + Ctrl/⌘ + Up or Down |
| List view and multiple selection | Shift + Ctrl/⌘ + O |
| Group or ungroup | Ctrl/⌘ + G or Shift + Ctrl/⌘ + G |
| Insert before or after | Ctrl/⌘ + Alt + T or Y |
| Paragraph or heading | Ctrl/⌘ + Alt + 0 to 6 |
| Copy or paste styles | Ctrl/⌘ + Alt + C or V |
| Remove block | Shift + Alt + Z |
| Markdown mode or fullscreen | Ctrl/⌘ + Shift + Alt + M or F |
| Focus the block toolbar | Alt + F10 |
| Show shortcuts | Shift + Alt + H |
| Save | Ctrl/⌘ + S |

Start a paragraph with `##`, `>`, `-`, `1.` or `[]` and press Space to turn it into
a heading, quote, list or checklist. The block picker and **Commands** tab accept
arrow keys and Enter. In list view, choose **Headings** to jump through a long
document. Enter in the title moves to the first block. The up and down arrows
cross block boundaries. Backspace and Delete join adjacent unlocked paragraphs
in the same layout when the second paragraph has no anchor.

Paste formatted text into an empty paragraph to import supported headings,
paragraphs, quotes and lists as separate blocks. Pasting into an existing block
keeps supported inline formatting. The editor discards source styles, scripts
and external images. Paste an image file directly to upload it.

Open **⋯ → Block design** to preview and combine colors, typography, spacing,
borders, rounded corners and shadows. **Apply** commits the choices in one undo
step. **Reset** clears the sample and **Esc** dismisses changes. Copying styles
includes these settings and alignment. The `design` array holds named presets,
so themes can restyle them using the `data-design` attribute in the public HTML.

Use the block menu for anchors and position locking. The list view moves,
duplicates and removes selected blocks together. Editor preferences
include a floating toolbar, spotlight, distraction-free and fullscreen modes.
Select adjacent unlocked blocks in list view and use **Layout → Group** for
columns, a row, a stack or a grid. Choose any member to ungroup. Layouts are
one level deep. The API keeps the blocks in order and marks adjacent members
with a shared group ID and layout. The visual editor keeps them in reading order.
Open **Preview** to check the layout at the site's width.

The inserter groups 65 block types by purpose. Tables use one row per line and `|`
between cells in Markdown mode. In visual mode type directly into each cell.
Enter adds a row. Select a cell to insert or remove its row or column.
Large tables above 1,000 cells stay in source mode. Lists use one item per
line. A checklist recognizes `[x]`.

Open **+ → My patterns** to save the current block or a selection from list view.
Patterns are private to the writer. Each insertion is independent. A library
holds up to 20 patterns of 30 blocks each and 256 KiB in total.

Use a supported YouTube or Vimeo URL for a player. Other embeds become links.
For tabs and accordions, write one `Title|Content` pair per line. A playlist
accepts audio files from the library and one title per line. Site blocks can
display site identity and entry metadata. Latest posts and Page list use public
records, with a count between 1 and 50. Custom field displays a scalar field
by its key. For example, enter `reading_minutes` to show the ReadingTime plugin's result.

Choose **Upload** or drop files into the editor. Images, video, audio and
downloadable files are stored in [RustFS](operations.md#rustfs). Paste an image
into a visual block or choose an existing file in **Media**. Use **Link** to
attach a file to selected text in both visual and Markdown mode. Text also
supports direct `mailto:` and `tel:` links. Use **Replace** to change a file
without losing the block's formatting. Gallery and playlist cards let you edit
captions, reorder or remove items. Removing an item keeps the original in RustFS.
Markdown mode stores the URLs separated by spaces and one caption per line.
Collections above 32 items use the source fields.

Open **Media settings** for the display width, aspect ratio and crop focus.
These options leave the uploaded file intact. Video posters can come from the
library. Videos support muted autoplay. Audio and video support repeat and
muted playback. Previews in the editor require a click. Give images alternative
text before publishing. Wait for the upload to finish before saving.
The limit is 64 MiB per file. The adapter buffers each file in memory and supports
single-range responses for playback. Links are public. Active document formats
such as HTML and SVG are downloads.

Autosave checks for edits every five seconds. Reopen the same entry to recover
the last private copy. New posts and pages each have one unsaved slot per writer.
Saving replaces the stored version. The Published checkbox controls visibility.
Revisions show up to ten earlier edits within a 4 MiB budget. Opening a revision
loads the editor. Save explicitly to publish the restored version.

The toolbar and block model are inspired by Gutenberg. Rustle has its own JSON
format. WordPress themes, PHP blocks, shortcodes, plugin-specific controls,
synced WordPress patterns and collaborative editing are outside this format.

## Search

Open **SEO** to configure identity, the public origin, title templates,
verification, local business information, feeds, crawling and redirects.
Use the content audit to find orphaned or old entries, missing descriptions,
repeated keyphrases and broken internal post or page links. Quick edit changes
metadata without rewriting the article. The settings JSON can be exported and
imported. Treat those settings as public.

In the document sidebar, set a focus phrase, synonyms and related phrases.
Inspect the search snippet, social cards, schema and indexing choices.
The live preview supports site templates and images from the media library.
The readability checks include sentence length, paragraphs, headings and
English-specific estimates. The local score is an editing aid. It does not
measure search rankings. English and Persian writers can use the same editor.

Templates support `%%title%%`, `%%site%%`, `%%sep%%`, `%%excerpt%%`,
`%%author%%` and `%%year%%`. For news, select NewsArticle, supply an RFC 3339
publication timestamp and enable the news sitemap. Only articles from the
previous two days qualify. The video sitemap needs a video block, a description
and a thumbnail. Rustle uses the video poster first and falls back to the
entry's cover or social image. JSON-LD covers site and publisher information,
breadcrumbs, articles, FAQs, how-to steps and eligible videos.

Redirects accept one rule per line. An ending `*` captures the remaining path
in `$1`. The two terminal statuses do not need a target.

```text
301 /journal/* /posts/$1
302 /today /pages/updates
410 /retired
451 /unavailable
```

The public listener serves robots directives, XML sitemaps, RSS, llms.txt and
structured search metadata. Drafts are excluded. Entries marked noindex can
still be viewed directly. Use a draft for unpublished content.

### IndexNow

To opt in, set `RUSTLE_INDEXNOW_KEY` to an 8–128 character key containing
letters, digits or hyphens and configure the public HTTPS origin. The public
site serves the verification file at `/<key>.txt`. Under **SEO → Content audit**,
choose **Send URL to IndexNow** on a published item. The server verifies visibility,
redirects and the canonical URL before sending one address to [IndexNow](https://www.indexnow.org/documentation).
No notification is sent on save. Acceptance does not guarantee inclusion in search.

Rustle implements its own search tools. It has no connection to Yoast's paid
AI, rank tracking, cloud integrations, Semrush data or WordPress-only add-ons.
It does not send article text to a third party for scoring.
