use super::*;
use crate::content::{self, Block, GROUPS};
use crate::domain::{Entry, validate_kind};
#[path = "patterns.rs"]
mod patterns;
#[path = "revisions.rs"]
mod revisions;

/// Browsers submit controls in DOM order. Each block starts with its type, so
/// reorder, duplicate and delete work without renumbering form fields.
pub(super) fn parse(values: Vec<(String, String)>) -> Api<(Fields, Vec<Block>)> {
    let mut fields = Fields::new();
    let mut blocks = Vec::<Block>::new();
    for (name, value) in values {
        let value = value.replace("\r\n", "\n");
        if name == "block" {
            if blocks.len() >= content::MAX_BLOCKS || !content::known(&value) {
                return Err(BAD);
            }
            blocks.push(Block {
                kind: value,
                ..Default::default()
            });
        } else if let Some(key) = name.strip_prefix("block_") {
            let block = blocks.last_mut().ok_or(BAD)?;
            match key {
                "text" => block.text = value,
                "group" => block.group = serde_json::from_str(&value).map_err(|_| BAD)?,
                "url" => block.url = value,
                "alt" => block.alt = value,
                "width" => {
                    if !value.is_empty() {
                        block.media.width = Some(
                            value
                                .parse::<u16>()
                                .ok()
                                .filter(|n| (1..=8192).contains(n))
                                .ok_or(BAD)?,
                        )
                    }
                }
                "ratio"
                    if matches!(value.as_str(), "" | "1:1" | "4:3" | "3:2" | "16:9" | "9:16") =>
                {
                    block.media.ratio = value
                }
                "position"
                    if matches!(value.as_str(), "" | "top" | "bottom" | "left" | "right") =>
                {
                    block.media.position = value
                }
                "poster" => block.media.poster = value,
                "loop" => block.media.repeat = true,
                "muted" => block.media.muted = true,
                "autoplay" => block.media.autoplay = true,
                "label" => block.label = value,
                "align" => block.align = value,
                "anchor" => block.anchor = value,
                "style" => block.style = value,
                "design" => block.design = content::design::selected(&value),
                "locked" => block.locked = true,
                _ => return Err(BAD),
            }
        } else {
            fields.insert(name, value);
        }
    }
    Ok((fields, blocks))
}

pub(super) async fn edit(db: &Cms, v: &View, user: &User) -> Api<Response> {
    validate_kind(&v.kind).map_err(|_| BAD)?;
    let mut entry = if v.slug.is_empty() {
        if !user.role.allows(Permission::Write) {
            return Err(DENIED);
        }
        Entry {
            kind: v.kind.clone(),
            slug: String::new(),
            updated: 0,
            content: Content {
                title: String::new(),
                body: String::new(),
                published: false,
                fields: Default::default(),
            },
        }
    } else {
        db.original(&v.kind, &v.slug).await.map_err(api_error)?
    };
    let versions = if user.role.allows(Permission::Write) {
        let copies = revisions::Versions::load(db, user, &entry).await?;
        copies.restore(&v.restore, &mut entry)?;
        copies.controls(&entry)
    } else {
        html! {}
    };
    let metadata = if user.role.allows(Permission::Metadata) {
        insights::metadata(db, &entry, user.role.allows(Permission::Write)).await?
    } else {
        html! {}
    };
    let patterns = if user.role.allows(Permission::Write) {
        patterns::controls(db, user).await?
    } else {
        html! {}
    };
    let proof = if user.role.allows(Permission::Write) {
        html! {}
    } else {
        content::render(db, &entry.content, entry.updated, None)
            .await
            .map_err(api_error)?
    };
    Ok(editor(&entry, user, versions, metadata, patterns, proof))
}

fn media_settings(block: &Block) -> Markup {
    let media = &block.media;
    html! {
        details.media-settings {
            summary { (t("Media settings")) }
            div.tools.dimensions {
                label { (t("Width (px)"))
                    input type="number" min="1" max="8192" name="block_width" value=[media.width] placeholder=(t("Auto"));
                }
                label { (t("Aspect ratio"))
                    select name="block_ratio" {
                        option value="" { (t("Original")) }
                        @for ratio in ["1:1","4:3","3:2","16:9","9:16"] {
                            option value=(ratio) selected[media.ratio==ratio] { (ratio) }
                        }
                    }
                }
                label { (t("Crop focus"))
                    select name="block_position" {
                        @for (id,name) in [("","Center"),("top","Top"),("bottom","Bottom"),("left","Left"),("right","Right")] {
                            option value=(id) selected[media.position==id] { (t(name)) }
                        }
                    }
                }
            }
            div.tools.poster {
                label { (t("Video poster"))
                    input name="block_poster" value=(media.poster) placeholder="https://" dir="ltr";
                }
                button type="button" data-do="poster" { (t("Choose image")) }
            }
            div.tools.playback {
                label { input type="checkbox" name="block_loop" checked[media.repeat];(t("Loop")) }
                label { input type="checkbox" name="block_muted" checked[media.muted];(t("Start muted")) }
                label { input type="checkbox" name="block_autoplay" checked[media.autoplay];(t("Autoplay muted")) }
            }
        }
    }
}

fn design_dialog() -> Markup {
    html! {
        dialog #design aria-labelledby="design-heading" {
            div.bar {
                h2 #design-heading { (t("Block design")) }
                button type="button" data-do="close" aria-label=(t("Close")) { "×" }
            }
            div.sample-region {
                div #design-sample inert dir="auto" data-default=(t("Preview")) {}
            }
            div.options {
                @for &(label, choices) in content::design::OPTIONS {
                    label { (t(label))
                        select {
                            option value="" { (t("Default")) }
                            @for &(id, name) in choices {
                                option value=(id) { (t(name)) }
                            }
                        }
                    }
                }
            }
            div.bar {
                button type="button" data-do="reset-design" { (t("Reset")) }
                button.primary type="button" data-do="apply-design" { (t("Apply")) }
            }
        }
    }
}

fn block_controls(block: &Block) -> Markup {
    let tools = [
        ("up", "↑", "Move up"),
        ("down", "↓", "Move down"),
        ("bold", "B", "Bold"),
        ("italic", "I", "Italic"),
        ("strike", "S", "Strikethrough"),
        ("link", "↗", "Link"),
        ("unlink", "↛", "Unlink"),
        ("underline", "U", "Underline"),
        ("highlight", "✦", "Highlight"),
        ("code", "<>", "Inline code"),
        ("sub", "x₂", "Subscript"),
        ("sup", "x²", "Superscript"),
        ("clear", "Tx", "Clear formatting"),
        ("duplicate", "⧉", "Duplicate"),
        ("remove", "×", "Remove"),
    ];
    html! {
        div.unit data-kind=(block.kind) data-align=(block.align) data-layout=[block.group.map(|group|group.layout.name())]
            data-default=(t("Type / to choose a block")) data-field=(t("Field name"))
            data-limit=(t("Number of entries (1–50)")) data-items=(t("One per line"))
            data-pair=(t("Title | Content")) data-dynamic=(t("Shown in preview")) {
            div.toolbar role="toolbar" aria-label=(t("Block tools")) {
                button type="button" draggable="true" title=(t("Drag")) { "⠿" }
                select name="block" aria-label=(t("Block type")) {
                    @for &(category, group) in GROUPS {
                        optgroup label=(t(category)) {
                            @for &(id,name) in group {
                                option value=(id) selected[id==block.kind]{ (t(name)) }
                            }
                        }
                    }
                }
                input type="hidden" name="block_group" value=(json!(block.group));
                input type="hidden" name="block_design" value=(block.design.join(" "));
                select name="block_align" aria-label=(t("Alignment")) {
                    @for (id,name) in [("","Auto"),("left","Left"),("center","Center"),("right","Right"),("wide","Wide"),("full","Full width")]{
                        option value=(id) selected[id==block.align] { (t(name)) }
                    }
                }
                @for (action,symbol,label) in tools {
                    button type="button" data-do=(action) title=(t(label)) aria-label=(t(label)){ (symbol) }
                }
            }
            details.block-settings{
                summary{(t("Block settings"))}
                div.tools{
                    label{(t("Style"))
                        select name="block_style"{
                            @for (id,label) in [("","Default"),("large","Large"),("small","Small"),("accent","Accent"),("muted","Muted"),("boxed","Boxed"),("outline","Outline"),("round","Rounded")]{
                                option value=(id) selected[id==block.style]{(t(label))}
                            }
                        }
                    }
                    button type="button" data-do="design" { (t("Block design")) }
                    label{(t("HTML anchor")) input name="block_anchor" value=(block.anchor) maxlength="128";}
                    label{input type="checkbox" name="block_locked" checked[block.locked];(t("Lock position"))}
                    button type="button" data-do="before"{(t("Insert before"))}
                    button type="button" data-do="after"{(t("Insert after"))}
                    button type="button" data-do="copy-style"{(t("Copy styles"))}
                    button type="button" data-do="paste-style"{(t("Paste styles"))}
                }
            }
            input.question name="block_label" value=(block.label) placeholder=(t("Label"))
                data-label=(t("Label")) data-image=(t("Image link")) data-cite=(t("Citation")) aria-label=(t("Label"));
            input.source name="block_url" value=(block.url) placeholder=(t("Link")) aria-label=(t("Link")) dir="ltr";
            input.alternative name="block_alt" value=(block.alt) placeholder=(t("Alternative text")) aria-label=(t("Alternative text"));
            button.pick-media type="button" data-do="pick" data-add=(t("Add media"))
                data-replace=(t("Replace")) { (t("Add media")) }
            (media_settings(block))
            div.block-body data-design=(block.design.join(" ")) {
                div.media-preview data-earlier=(t("Move earlier")) data-later=(t("Move later"))
                    data-remove=(t("Remove from block")) data-replace=(t("Replace"))
                    data-caption=(t("Caption")) data-title=(t("Track title")) {}
                div.table-editor hidden {
                    div.sheet { table {} }
                    div.tools {
                        @for (id, label) in [("row","Add row"),("column","Add column"),
                                              ("delete-row","Delete row"),("delete-column","Delete column")] {
                            button type="button" data-table=(id) { (t(label)) }
                        }
                    }
                }
                div.rich hidden contenteditable="true" role="textbox" aria-multiline="true"
                    aria-label=(t("Content")) data-placeholder=(t("Type / to choose a block")) dir="auto" {}
                textarea name="block_text" rows="1" dir="auto" aria-label=(t("Content"))
                    placeholder=(t("Type / to choose a block")) { (block.text) }
            }
        }
    }
}

fn editor(
    entry: &Entry,
    user: &User,
    versions: Markup,
    metadata: Markup,
    patterns: Markup,
    proof: Markup,
) -> Response {
    let content = &entry.content;
    let can_write = user.role.allows(Permission::Write);
    let blocks = content::blocks(content).unwrap_or_else(|| {
        // Imported API entries store blank lines between paragraphs. Preserve
        // their exact text and keep the last block intact for very large imports.
        content
            .body
            .splitn(content::MAX_BLOCKS, "\n\n")
            .map(|text| Block {
                kind: "paragraph".into(),
                text: text.to_owned(),
                ..Default::default()
            })
            .collect()
    });
    let mut fields = content.fields.clone();
    for key in ["blocks", "words", "excerpt", "featured", "alt", "seo"] {
        fields.remove(key);
    }
    let field = |key: &str| {
        content
            .fields
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let saved = entry.updated > 0;
    document(
        "editor",
        "Editor",
        html! {
            main{
                form #editor method="post" action="/admin" {
                    (csrf(user))
                    input type="hidden" name="kind" value=(entry.kind);
                    input type="hidden" name="updated" value=(entry.updated);
                    div.editbar{
                        a #cancel aria-label=(t("Close")) href=(format!("/admin?view={}",entry.kind)) { "×" }
                        @if can_write {
                            button #add.primary type="button" data-do="add" title=(t("Add block")) { "+" }
                            button #undo type="button" data-do="undo" title=(t("Undo")) { "↶" }
                            button #redo type="button" data-do="redo" title=(t("Redo")) { "↷" }
                            button #source type="button" data-do="source" aria-pressed="false" title=(t("Markdown mode")) { "<>" }
                            button #outline type="button" data-do="outline" title=(t("List view")) { "☰" }
                        }
                        span #editing role="status" data-saved=(t("Autosaved")) data-dirty=(t("Unsaved")) data-failed=(t("Autosave failed")) { (t(if content.published{"Published"}else{"Draft"})) }
                        button type="button" data-do="settings" title=(t("Settings")) aria-label=(t("Settings")) { "◫" }
                        button name="action" value="preview" formtarget="_blank" formnovalidate { (t("Preview")) }
                        @if can_write {
                            button.primary name="action" value="save" { (t("Save")) }
                        } @else if user.role.allows(Permission::Metadata) {
                            button.primary name="action" value="metadata" { (t("Save")) " " (t("SEO")) }
                        }
                    }
                    div.workspace{
                        aside #blocks-list hidden {
                            div.bar{
                                h3 { (t("List view")) }
                                button #headings type="button" aria-pressed="false" data-do="headings" { (t("Headings")) }
                            }
                            div #batch-tools {
                                div.tools{
                                    @for (id,icon,label) in [("up","↑","Move up"),("down","↓","Move down"),
                                        ("duplicate","⧉","Duplicate"),("remove","×","Remove")]{
                                        button type="button" data-batch=(id) aria-label=(t(label)) title=(t(label)){(icon)}
                                    }
                                }
                                label { (t("Layout"))
                                    select #group-layout {
                                        @for (id,name) in [("group","Group"),("columns","Columns"),("grid","Grid"),("row","Row"),("stack","Stack")] {
                                            option value=(id) {(t(name))}
                                        }
                                    }
                                }
                                div.tools {
                                    button type="button" data-batch="group" {(t("Group"))}
                                    button type="button" data-batch="ungroup" {(t("Ungroup"))}
                                }
                                small #group-notice role="status" data-error=(t("Select at least two adjacent unlocked blocks.")){}
                            }
                            div #outline-items data-select=(t("Select block")) data-empty=(t("No headings yet")) {}
                            small #document-counts { span #word-total{} " " (t("words")) " · " span #block-total{} " " (t("blocks")) }
                        }
                        div.paper {
                            div #writing{
                                textarea #title name="title" rows="1" placeholder=(t("Add title"))
                                    aria-label=(t("Title")) required dir="auto" readonly[!can_write]{ (content.title) }
                                @if can_write {
                                    div #blocks data-max=(content::MAX_BLOCKS) { @for block in &blocks { (block_controls(block)) } }
                                    div.tools {
                                        button type="button" data-do="library" { (t("Media")) }
                                        label.file { (t("Upload")) input type="file" multiple id="upload"; }
                                        small #upload-status role="status" data-failed=(t("Upload failed"))
                                            data-max=(crate::media::MAX_UPLOAD)
                                            data-limit=(t("Choose one file up to 64 MiB."))
                                            data-store=(t("Check RustFS configuration and bucket permissions."))
                                            data-mismatch=(t("Choose a file of the same type."))
                                            data-stored=(t("File saved to Media. Choose where to insert it."))
                                            data-busy=(t("Wait for the upload to finish.")) {}
                                    }
                                    button #append type="button" data-do="add" { "+ " (t("Add block")) }
                                } @else {
                                    input type="hidden" name="featured" value=(field("featured"));
                                    textarea hidden name="excerpt" { (field("excerpt")) }
                                    div #proof { (proof) }
                                }
                            }
                        }
                        aside #inspector {
                            h3 { (t("Document")) }
                            @if can_write{
                                details{
                                    summary{(t("Editor preferences"))}
                                    @for (id,label) in [("spotlight","Spotlight"),("focus","Distraction free"),("floating","Floating toolbar")]{
                                        label{input type="checkbox" data-mode=(id);(t(label))}
                                    }
                                    button type="button" data-do="fullscreen" {(t("Fullscreen"))}
                                    button type="button" data-do="shortcuts" {(t("Shortcuts"))}
                                }
                            }
                            (versions)
                            label{
                                (t("Slug"))
                                input name="slug" value=(entry.slug) required readonly[saved]
                                    dir="ltr" maxlength="128" pattern="[a-z0-9]+(-[a-z0-9]+)*";
                            }
                            label {
                                input type="checkbox" name="published" checked[content.published] disabled[!can_write];
                                (t("Published"))
                            }
                            @if can_write{
                                label { (t("Excerpt")) textarea name="excerpt" rows="3" { (field("excerpt")) } }
                                details {
                                    summary { (t("Featured image")) }
                                    label { (t("Link")) input name="featured" value=(field("featured")); }
                                    button type="button" data-do="featured" { (t("Choose image")) }
                                    label { (t("Alternative text")) input name="alt" value=(field("alt")); }
                                }
                                details {
                                    summary { (t("Custom fields")) }
                                    textarea #fields name="fields" dir="ltr" rows="6" { (serde_json::to_string_pretty(&fields).unwrap()) }
                                }
                            }
                            @if user.role.allows(Permission::Metadata){
                                (metadata)
                            }
                            @if saved&&can_write {
                                details {
                                    summary { (t("Remove")) }
                                    button.danger name="action" value="delete" formnovalidate { (t("Permanently delete")) }
                                }
                            }
                        }
                    }
                    dialog #library {
                        div.bar {
                            h2 { (t("Media")) }
                            button type="button" data-do="close" aria-label=(t("Close")) { "×" }
                        }
                        div #link-tools hidden {
                            label { (t("Link")) input id="href" dir="ltr" placeholder="https://"; }
                            button.primary type="button" data-do="apply-link" { (t("Apply")) }
                        }
                        div.tools {
                            input type="search" id="find-media" aria-label=(t("Search")) placeholder=(t("Search"));
                            label.file { (t("Upload")) input type="file" id="choose-upload"; }
                        }
                        p { (t("Anyone with the link can open an uploaded file.")) }
                        small #picker-status role="status" {}
                        div.media-grid #library-items {}
                    }
                    @if can_write { (design_dialog()) }
                    dialog #shortcuts aria-labelledby="shortcuts-heading" {
                        div.bar {
                            h2 #shortcuts-heading { (t("Shortcuts")) }
                            button type="button" data-do="close" aria-label=(t("Close")) { "×" }
                        }
                        @for (label, keys) in [
                            ("Add block","/"), ("Commands","Ctrl/⌘ Alt K"), ("Bold","Ctrl/⌘ B"), ("Italic","Ctrl/⌘ I"),
                            ("Underline","Ctrl/⌘ U"), ("Link","Ctrl/⌘ K"), ("Unlink","Ctrl/⌘ ⇧ K"),
                            ("Heading","Ctrl/⌘ Alt 1–6"), ("Paragraph","Ctrl/⌘ Alt 0"),
                            ("Insert before","Ctrl/⌘ Alt T"), ("Insert after","Ctrl/⌘ Alt Y"),
                            ("Duplicate","Ctrl/⌘ ⇧ D"), ("Remove","⇧ Alt Z"),
                            ("Move up","Ctrl/⌘ ⇧ ↑"), ("Move down","Ctrl/⌘ ⇧ ↓"),
                            ("Copy styles","Ctrl/⌘ Alt C"), ("Paste styles","Ctrl/⌘ Alt V"),
                            ("List view","Ctrl/⌘ ⇧ O"), ("Block tools","Alt F10"),
                            ("Group","Ctrl/⌘ G"), ("Ungroup","Ctrl/⌘ ⇧ G"),
                            ("Markdown mode","Ctrl/⌘ ⇧ Alt M"), ("Fullscreen","Ctrl/⌘ ⇧ Alt F"),
                            ("Undo","Ctrl/⌘ Z"), ("Redo","Ctrl/⌘ ⇧ Z"), ("Save","Ctrl/⌘ S"), ("Shortcuts","⇧ Alt H")
                        ] {
                            div {span { (t(label)) } kbd dir="ltr" { (keys) }}
                        }
                    }
                    dialog #inserter {
                        div.bar {
                            div.picker-tabs {
                                button #show-blocks type="button" data-do="add" aria-pressed="true" { (t("Add block")) }
                                button #show-commands type="button" data-do="commands" aria-pressed="false" { (t("Commands")) }
                            }
                            button type="button" data-do="close" aria-label=(t("Close")) { "×" }
                        }
                        input type="search" id="find-block" placeholder=(t("Search")) aria-label=(t("Search"));
                        div #commands.block-group hidden {
                            @for (id,label) in [
                                ("design","Block design"),("library","Media"),("before","Insert before"),
                                ("after","Insert after"),("duplicate","Duplicate"),("copy-style","Copy styles"),
                                ("paste-style","Paste styles"),("outline","List view"),("headings","Headings"),
                                ("settings","Settings"),("source","Markdown mode"),("fullscreen","Fullscreen"),
                                ("preview","Preview"),("shortcuts","Shortcuts")
                            ]{
                                button type="button" data-command=(id){ (t(label)) }
                            }
                        }
                        div #patterns {
                            (patterns)
                            h3{(t("Patterns"))}
                            @for (id,label) in [("feature","Feature story"),("faq","Questions and answers"),("intro","Introduction"),("cta","Call to action")]{
                                button type="button" data-pattern=(id){(t(label))}
                            }
                        }
                        div #choices {
                            @for &(category, group) in GROUPS {
                                section.block-group {
                                    h3 { (t(category)) }
                                    @for &(id,name) in group {
                                        button type="button" data-insert=(id) { (t(name)) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn draft(fields: &Fields, blocks: &[Block], original: Option<&Entry>) -> Api<Content> {
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    let mut content = Content {
        title: get("title").trim().into(),
        body: content::text(blocks),
        fields: serde_json::from_str(get("fields")).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Custom fields must be a JSON object.",
            )
        })?,
        published: fields.contains_key("published"),
    };
    if let Some(seo) = original.and_then(|e| e.content.fields.get("seo")) {
        content.fields.insert("seo".into(), seo.clone());
    }
    if !blocks.is_empty() {
        content.fields.insert("blocks".into(), json!(blocks));
    }
    for key in ["excerpt", "featured", "alt"] {
        if !get(key).is_empty() {
            content.fields.insert(key.into(), get(key).into());
        }
    }
    insights::update(&mut content, fields);
    Ok(content)
}

pub(super) async fn apply(
    db: &Cms,
    user: &User,
    fields: Fields,
    blocks: Vec<Block>,
) -> Api<Response> {
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    let (kind, slug, action) = (get("kind"), get("slug"), get("action"));
    if matches!(action, "save-pattern" | "remove-pattern") {
        if !user.role.allows(Permission::Write) {
            return Err(DENIED);
        }
        return patterns::change(db, user, &fields).await;
    }
    validate_kind(kind).map_err(|_| BAD)?;
    let back = Redirect::to(&format!("/admin?view={kind}")).into_response();
    if action == "preview" && !user.role.allows(Permission::Write) {
        let entry = db.original(kind, slug).await.map_err(api_error)?;
        return preview(db, &entry.content, entry.updated).await;
    }
    let metadata = action == "metadata" && user.role.allows(Permission::Metadata);
    if !metadata && !user.role.allows(Permission::Write) {
        return Err(DENIED);
    }
    let updated = get("updated").parse::<i64>().map_err(|_| BAD)?;
    let original = if updated == 0 && matches!(action, "preview" | "autosave" | "discard") {
        None
    } else {
        match db.original(kind, slug).await {
            Ok(entry) => Some(entry),
            Err(crate::application::Error::Rule(crate::domain::RuleError::Missing)) => None,
            Err(err) => return Err(api_error(err)),
        }
    };
    if action != "preview" && original.as_ref().map_or(0, |e| e.updated) != updated {
        return Err((
            StatusCode::CONFLICT,
            "Entry changed or slug taken. Go back and copy your work before reloading.",
        ));
    }
    if metadata {
        let mut entry = original.ok_or(BAD)?;
        revisions::keep(db, entry.clone()).await?;
        insights::update(&mut entry.content, &fields);
        db.save(kind.into(), slug.into(), entry.content)
            .await
            .map_err(api_error)?;
        return Ok(back);
    }
    let source = if updated == 0 { "" } else { slug };
    if matches!(action, "delete" | "discard") {
        if action == "delete" {
            db.remove(kind, slug).await.map_err(api_error)?;
        }
        revisions::discard(db, user, kind, source, action == "delete").await?;
        return Ok(back);
    }
    let content = draft(&fields, &blocks, original.as_ref())?;
    match action {
        "preview" => preview(db, &content, crate::now()).await,
        "autosave" => {
            revisions::autosave(
                db,
                user,
                Entry {
                    kind: kind.into(),
                    slug: slug.into(),
                    content,
                    updated,
                },
            )
            .await
        }
        "save" => {
            if let Some(entry) = original {
                revisions::keep(db, entry).await?;
            }
            db.save(kind.into(), slug.into(), content)
                .await
                .map_err(api_error)?;
            revisions::discard(db, user, kind, source, false).await?;
            Ok(back)
        }
        _ => Err(BAD),
    }
}

async fn preview(db: &Cms, content: &Content, updated: i64) -> Api<Response> {
    let body = content::render(db, content, updated, None)
        .await
        .map_err(api_error)?;
    Ok(document(
        "editor-preview",
        "Preview",
        html! {
            main.paper {
                div #proof dir="auto" {
                    h1{ (content.title) }
                    (body)
                }
            }
        },
    ))
}
