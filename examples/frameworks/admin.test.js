import assert from "node:assert/strict";
import { copyFile, mkdir } from "node:fs/promises";
import { join } from "node:path";
import { randomBytes } from "node:crypto";

async function checkBlockTools(p) {
  const keys = shortcut => p.keyboard.press(shortcut);
  const blocks = p.locator(".unit");
  const first = blocks.first();
  await first.locator(".rich").click();
  await first.locator(".block-settings summary").click();
  await first.locator("[data-do=design]").click();
  await p.getByLabel("Font family").selectOption("font-serif");
  await p.getByLabel("Corner radius").selectOption("radius-md");
  await p.click("[data-do=apply-design]");
  const design = first.locator("[name=block_design]");
  assert.equal(await design.inputValue(), "font-serif radius-md");
  await p.click("#undo");
  assert.equal(await design.inputValue(), "");
  await p.click("#redo");
  await blocks.last().locator(".rich:visible,textarea:visible").first().click();
  await keys("Control+Alt+y");
  await p.keyboard.type("## ");
  assert.equal(await blocks.last().getAttribute("data-kind"), "h2");
  await keys("Control+Alt+0");
  await keys("Control+/");
  await p.fill("#find-block", "Table");
  await keys("ArrowDown");
  await keys("Enter");
  const cell = p.locator(".sheet input").first();
  await cell.fill("شهر 🙂");
  await cell.selectText();
  await keys("Control+b");
  assert.equal(await cell.inputValue(), "**شهر 🙂**");
  await blocks.last().locator("[data-table=column]").click();
  assert.equal(await p.locator(".sheet input").count(), 6);

  await p.click("#add");
  await p.click("#my-patterns summary");
  await p.fill("#pattern-name", "Locations");
  await p.click("#save-pattern");
  await p.click("[data-apply-pattern]");
  assert.equal(await p.locator(".sheet input").count(), 12);
  await p.click("#undo");
  assert.equal(await p.locator(".sheet input").count(), 6);

  await p.click("#outline");
  await p.check('[data-select-index="0"]');
  await p.check('[data-select-index="1"]');
  await p.selectOption("#group-layout", "columns");
  await keys("Control+g");
  assert.equal(await p.locator(".unit[data-layout=columns]").count(), 2);
  await p.click("#outline");

  if (!process.env.RUSTLE_S3_ENDPOINT) return;
  await p.click("#add");
  await p.click("[data-insert=gallery]");
  const gallery = p.locator(".unit[data-kind=gallery]");
  await p.locator("#upload").setInputFiles(["../../site/preview.png","../../site/preview.png"]);
  await p.waitForSelector("#editor:not([aria-busy])");
  await gallery.locator(".media-settings summary").click();
  await gallery.locator("[name=block_width]").fill("140");
  await gallery.locator("[name=block_ratio]").selectOption("1:1");
  const captions = gallery.locator("input[data-caption]");
  await captions.first().fill("One");
  await captions.last().fill("Two");
  const urls = () => gallery.locator("[name=block_url]").inputValue();
  const [one, two] = (await urls()).split(" ");
  await gallery.locator("[data-media=earlier]").last().click();
  assert.equal(await urls(), two + " " + one);
  assert.equal(await captions.first().inputValue(), "Two");
  await gallery.locator("[data-media=remove]").last().click();
  assert.equal(await urls(), two);
  await p.click("#undo");
  assert.equal(await urls(), two + " " + one);
}

export async function testAdmin(browser, api, site, token, root) {
  const p = await browser.newPage();
  const errors = [];
  p.setDefaultTimeout(15000);
  p.on("pageerror", error => errors.push(error.message));
  const password = randomBytes(22).toString("hex");
  await p.goto(api + "/admin");
  await p.fill("[name=token]", token);
  await p.fill("[name=identity]", "writer");
  await p.fill("[name=email]", "writer@example.org");
  await p.fill("#password", password);
  await p.click("[value=setup]");
  await p.waitForSelector("#rows");

  // API entries without block metadata must survive a round trip through the editor.
  const body = "نوشته 🙂\nSecond line\n\nAnother paragraph";
  const imported = await fetch(api + "/admin/pages/imported", {
    method: "PUT",
    headers: { Authorization: "Bearer " + token, "Content-Type": "application/json" },
    body: JSON.stringify({ title: "Imported", body, published: true }),
  });
  assert.equal(imported.status, 200);
  await p.goto(api + "/admin?view=edit&kind=pages&slug=imported");
  await p.waitForSelector("#editor[data-ready=true]");
  const importedText = p.locator(".rich");
  assert.deepEqual(await importedText.allInnerTexts(), body.split("\n\n"));
  await p.press("#title", "Enter");
  await p.keyboard.press("Control+Alt+k");
  await p.fill("#find-block", "headings");
  await p.press("#find-block", "Enter");
  assert.equal(await p.innerText("#block-total"), "2");
  await p.click("#outline");
  await importedText.last().evaluate(el => {
    el.focus();
    const selection = window.getSelection();
    selection.selectAllChildren(el);
    selection.collapseToStart();
  });
  await p.keyboard.press("Backspace");
  assert.equal(await importedText.count(), 1);
  await p.click("#undo");
  await importedText.last().selectText();
  await importedText.last().evaluate(el => {
    const data = new DataTransfer();
    data.setData("text/html", '<b>متن</b> <em>test</em> <a href="javascript:bad()">label</a>');
    el.dispatchEvent(new ClipboardEvent("paste", {clipboardData:data, bubbles:true, cancelable:true}));
  });
  assert.equal(await p.locator("[name=block_text]").last().inputValue(), "**متن** *test* label");
  await p.click("#undo");
  await p.click("button[value=save]");
  await p.waitForSelector("#rows");
  assert.equal((await (await fetch(api + "/pages/imported")).json()).body, body);

  const open = view => p.click(`a[href$="view=${view}"]`);
  await open("users");
  await p.fill("[name=username]", "search");
  await p.fill("[type=email]", "search@example.org");
  await p.selectOption("[name=role]", "seo_manager");
  await p.fill("[name=initial_password]", password);
  await p.fill("[name=password]", password);
  await p.click("[value=create]");
  await p.getByText("search · SEO Manager", {exact:true}).waitFor();
  await open("account");
  await p.click("[value=enroll]");
  await p.waitForSelector("#pair img");
  await p.click("a.language");
  assert.equal(await p.locator("html").getAttribute("dir"), "rtl");
  await p.reload();
  assert.equal(await p.locator("html").getAttribute("lang"), "fa");
  await p.click("a.language");

  const install = async (view, directory, label) => {
    await open(view);
    await p.locator("[webkitdirectory]").setInputFiles(directory);
    await p.locator("#install form").last().locator("button").click();
    const card = p.locator("article").filter({hasText:label});
    await card.locator("button").click();
    await card.locator(".live").waitFor();
  };
  await install("themes", "../../themes/Asar", "Asar");
  assert.match(await (await fetch(site)).text(), /paper\.css/);
  const reading = join(root, "ReadingTime");
  await mkdir(reading);
  await copyFile("../../plugins/ReadingTime/plugin.md", join(reading, "plugin.md"));
  await copyFile("../../target/wasm32-unknown-unknown/release/reading_time.wasm", join(reading, "plugin.wasm"));
  await install("plugins", reading, "content.after_read");
  await p.setViewportSize({width:375,height:844});
  assert.equal(await p.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
  await p.setViewportSize({width:1366,height:880});

  await open("seo");
  await p.fill("[name=site_siteName]", "Editorial desk");
  await p.getByText("Redirects",{exact:true}).click();
  await p.fill("[name=redirects]", "301 /old/* /posts/$1\n410 /gone");
  await p.click("button[value=search-settings]");
  assert.equal((await fetch(site + "/gone")).status,410);
  await open("posts");
  await p.click("a.primary");
  const ready = () => p.waitForSelector("#editor[data-ready=true]");
  await ready();
  await p.fill("#title","Writing");
  await p.fill("[name=slug]","writing");
  const text = p.locator(".rich");
  // Turn off bold at the caret without removing it from earlier words.
  await text.first().click();
  await p.keyboard.press("Control+b");
  await p.keyboard.type("bold");
  await p.keyboard.press("Control+b");
  await p.keyboard.type(" plain");
  assert.equal(await p.inputValue("[name=block_text]"),"**bold** plain");
  await text.first().selectText();
  await p.click("[data-do=clear]");
  await text.first().fill("سلام 🙂 world");
  await text.first().selectText();
  await p.keyboard.press("Control+b");
  assert.equal(await p.locator("[name=block_text]").first().inputValue(), "**سلام 🙂 world**");
  await text.first().evaluate(e => {
    const selection = window.getSelection();
    selection.selectAllChildren(e);
    selection.collapseToEnd();
  });
  await p.keyboard.press("Enter");
  await p.keyboard.type("/");
  await p.click("[data-insert=h2]");
  await text.last().fill("Heading");
  await text.last().selectText();
  await p.keyboard.press("Control+i");
  await text.last().selectText();
  await p.keyboard.press("Control+k");
  await p.fill("#href","https://example.org/article");
  await p.press("#href","Enter");
  assert.equal(await text.last().locator("a").getAttribute("href"),"https://example.org/article");
  if (process.env.RUSTLE_S3_ENDPOINT) {
    let resume;
    const pending = new Promise(resolve => { resume = resolve; });
    await p.route("**/admin/files/upload", async route => {
      await pending;
      await route.continue();
    });
    await p.locator("#upload").setInputFiles(["../../site/preview.png","../../LICENSE"]);
    await p.waitForSelector("#editor[aria-busy]");
    await text.first().click();
    await p.keyboard.press("Control+s");
    assert.match(await p.innerText("#upload-status"), /Wait for/);
    resume();
    await p.waitForSelector(".unit[data-kind=file]");
    await p.waitForSelector("#editor:not([aria-busy])");
    await p.click("#source");
    const filename = p.locator(".unit[data-kind=file] textarea");
    await filename.fill("سند 🙂");
    await filename.selectText();
    await p.keyboard.press("Control+k");
    await p.fill("#find-media","license");
    await p.locator("#library-items button[data-name=LICENSE]").first().click();
    assert.match(await filename.inputValue(), /^\[سند 🙂\]\(\/media\//);
    await filename.fill("LICENSE");
    await p.click("#source");
    await text.first().selectText();
    await p.keyboard.press("Control+k");
    await p.fill("#find-media","license");
    await p.locator("#library-items button[data-name=LICENSE]").first().click();
    assert.match(await text.first().locator("a").getAttribute("href"), /^\/media\//);
    await p.locator("#inspector").getByText("Featured image", {exact:true}).click();
    await p.click("[data-do=featured]");
    await p.locator('#library-items button[data-name="preview.png"]').first().click();
  }
  await checkBlockTools(p);
  await p.click("#seo-inspector>summary");
  await p.fill("[name=seo_focus]", "سلام");
  await p.click("[data-do=suggest]");
  await p.getByText("Analysis & readability", {exact:true}).click();
  await p.waitForFunction(() => document.querySelector("[data-stat=mentions]").textContent === "1");
  await p.getByText("Autosaved",{exact:true}).waitFor();
  assert.equal((await fetch(site + "/posts/writing")).status,404);
  await p.reload();
  await p.click(".recover a");
  await ready();
  assert.equal(await p.inputValue("#title"),"Writing");
  assert.equal(await text.first().locator("strong").innerText(),"سلام 🙂 world");
  await p.check("[name=published]");
  await p.click("button[value=save]");
  await p.waitForSelector("#rows");
  const saved = await (await fetch(api + "/posts/writing")).json();
  assert.equal(saved.fields.reading_minutes,1);
  assert.equal(saved.fields.blocks[1].type,"h2");
  const published = await (await fetch(site + "/posts/writing")).text();
  assert.match(published, /<div class="columns">/);
  assert.match(published, /data-design="font-serif radius-md"/);
  assert.match(published,/<strong>سلام 🙂 world<\/strong>/);
  assert.match(published,/<em>Heading<\/em>/);
  assert.match(published,/<th><strong>شهر 🙂<\/strong><\/th>/);
  if (process.env.RUSTLE_S3_ENDPOINT) {
    assert.deepEqual(saved.fields.blocks.at(-1).media, {width:140,ratio:"1:1"});
    assert.match(published, /<figcaption>Two<\/figcaption>.*<figcaption>One<\/figcaption>/s);
  }
  await p.click("a.row");
  await ready();
  if (process.env.RUSTLE_S3_ENDPOINT) {
    // The initial HTML must load private-bucket images through the panel origin.
    assert.match(saved.fields.featured, /^\/media\//);
    for (const id of ["social-preview", "x-preview"]) {
      assert.equal(await p.locator(`#${id} img`).getAttribute("src"), saved.fields.featured);
    }
    assert.ok(published.includes(`property="og:image" content="${site}${saved.fields.featured}"`));
  }
  await p.fill("#title","New headline");
  await p.click("button[value=save]");
  await p.click("a.row");
  await ready();
  await p.getByText("Revisions",{exact:true}).click();
  await p.click("a.revision");
  assert.equal(await p.inputValue("#title"), "Writing");
  assert.equal((await (await fetch(api + "/posts/writing")).json()).title,"New headline");
  await p.click("#cancel");
  await open("plugins");
  await p.locator("article").filter({hasText:"content.after_read"}).getByText("Disable").click();
  assert.equal((await (await fetch(api + "/posts/writing")).json()).fields.reading_minutes,undefined);
  await p.click("[value=logout]");
  await p.fill("#identity","search");
  await p.fill("#password",password);
  await p.click("[value=login]");
  await p.click("a.row");
  assert.equal(await p.locator("#blocks").count(),0);
  await p.click("#seo-inspector>summary");
  await p.fill("[name=seo_title]","Updated by a search manager");
  await p.click("[value=metadata]");
  await p.waitForSelector("#rows");
  const metadata = await (await fetch(api + "/posts/writing")).json();
  assert.equal(metadata.fields.seo.title,"Updated by a search manager");
  assert.equal(metadata.title,"New headline");
  assert.equal(metadata.body,saved.body);
  assert.deepEqual(errors,[]);
  await p.close();
  console.log("Auth, roles, i18n, install, Rust/Wasm authoring, autosave and revisions passed");
}
