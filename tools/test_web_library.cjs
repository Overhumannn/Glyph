// Run with Playwright installed. Pass the generated Glyph.html as the first argument.
const assert = require("node:assert/strict");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const {browserType, offlinePage} = require("./test_offline.cjs");

async function main() {
  const browser = await browserType.launch({
    headless: true,
    executablePath: process.env.GLYPH_TEST_BROWSER || undefined,
  });
  try {
    const page = await offlinePage(browser);
    await page.addInitScript(() => {
      Object.defineProperty(navigator, "canShare", { value: data => data.files.length === 1 });
      Object.defineProperty(navigator, "share", { value: async ({ files }) => {
        const file = files[0];
        window.testAttachment = { name: file.name, bytes: Array.from(new Uint8Array(await file.arrayBuffer())) };
      } });
    });
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    const status = page.locator("#status");
    await status.filter({ hasText: "Local library" }).waitFor();
    for (const name of ["Первая", "Вторая"]) {
      await page.locator("#file").setInputFiles({
        name: name + ".txt", mimeType: "text/plain", buffer: Buffer.from(name + " — текст документа"),
      });
      await status.filter({ hasText: "Saved in this browser" }).waitFor();
      await page.locator("#home").click();
      await status.filter({ hasText: "Local library" }).waitFor();
    }
    const tile = name => page.locator(".doc-tile").filter({
      has: page.locator("strong").and(page.getByText(name, { exact: true })),
    });
    const menu = page.locator("#document-menu");
    const action = name => menu.getByRole("menuitem", { name, exact: true }).click();
    const dialog = page.locator("#dialog");
    const hiddenDoc = tile("Вторая");
    const hiddenId = await hiddenDoc.getAttribute("data-id");
    await hiddenDoc.locator(".doc-card").click({ button: "right" });
    await action("Hide from recents");
    await hiddenDoc.waitFor({ state: "detached" });
    await page.locator('[data-section="recent"]').click();
    assert.equal(await hiddenDoc.count(), 0);
    await page.reload();
    await status.filter({ hasText: "Local library" }).waitFor();
    assert.equal(await hiddenDoc.count(), 0);
    await page.getByRole("button", { name: "Hidden", exact: true }).click();
    await hiddenDoc.locator(".doc-card").click();
    await status.filter({ hasText: "Saved in this browser" }).waitFor();
    const paragraph = page.locator("#sheet p").filter({ hasText: "Вторая — текст документа" });
    await paragraph.click();
    await page.keyboard.press("End");
    await page.keyboard.insertText(" · сохранённая правка");
    await status.filter({ hasText: "Saved in this browser" }).waitFor();
    await page.locator("#home").click();
    await hiddenDoc.locator(".doc-more").click();
    await action("Show in recents");
    await hiddenDoc.waitFor({ state: "detached" });
    await page.locator('[data-section="all"]').click();
    assert.equal(await hiddenDoc.getAttribute("data-id"), hiddenId);
    await hiddenDoc.locator(".doc-card").click();
    await paragraph.filter({ hasText: "сохранённая правка" }).waitFor();
    await page.locator("#home").click();
    await status.filter({ hasText: "Local library" }).waitFor();
    await tile("Первая").locator(".doc-card").click({ button: "right" });
    await action("Rename…");
    await dialog.getByRole("textbox").fill("Проект");
    await dialog.getByRole("button", { name: "Save" }).click();
    await tile("Проект").waitFor();
    await page.locator("#list-view").click();
    await tile("Проект").locator(".doc-card").press("Shift+F10");
    await action("Make a copy");
    await tile("Проект (copy)").waitFor();
    await tile("Проект").locator(".doc-more").click();
    await action("Share…");
    await dialog.getByRole("button", { name: "Choose a recipient…" }).click();
    await page.waitForFunction(() => Boolean(window.testAttachment));
    const shared = await page.evaluate(async () => {
      const { name, bytes } = window.testAttachment;
      const opened = JSON.parse(new TextDecoder().decode(await glyphCodec(2, Uint8Array.from(bytes))));
      return { name, text: JSON.stringify(opened) };
    });
    assert.equal(shared.name, "Проект.docx");
    assert(shared.text.includes("Первая — текст документа"));
    await tile("Проект (copy)").locator(".doc-card").click({ button: "right" });
    await action("Move to Trash…");
    await dialog.getByRole("button", { name: "Move to Trash", exact: true }).click();
    await tile("Проект (copy)").waitFor({ state: "detached" });
    await page.locator('[data-section="trash"]').click();
    await tile("Проект (copy)").locator(".doc-more").click();
    await action("Restore");
    await tile("Проект (copy)").waitFor({ state: "detached" });
    await page.locator('[data-section="all"]').click();
    await tile("Проект (copy)").waitFor();
    assert.equal(await page.locator(".doc-tile").count(), 3);
    // Keep the import warning with the saved copy as the user moves between screens.
    const structuredWord = path.join(__dirname, "../crates/formats/tests/fixtures/structured-word.docx");
    await page.locator("#file").setInputFiles(structuredWord);
    const importWarning = page.locator("#import-warning");
    await importWarning.filter({hasText:"original Word layout"}).waitFor();
    assert.match(await importWarning.innerText(), /headers and footers/);
    await status.filter({hasText:"Saved in this browser"}).waitFor();
    await page.locator("#home").click();
    await tile("structured-word").locator(".doc-card").click();
    await importWarning.filter({hasText:"headers and footers"}).waitFor();
    const ephemeral = await offlinePage(browser);
    await ephemeral.addInitScript(() => Object.defineProperty(globalThis,"indexedDB",{
      get() { throw new DOMException("Storage unavailable","SecurityError"); }
    }));
    await ephemeral.addInitScript(() => Object.defineProperty(globalThis,"localStorage",{
      get() { throw new DOMException("Disk unavailable","SecurityError"); }
    }));
    await ephemeral.goto(page.url());
    await ephemeral.locator("#new").click();
    await ephemeral.locator("#sheet").click();
    await ephemeral.keyboard.insertText("A draft held in memory");
    await ephemeral.locator("#status").filter({hasText:"Browser storage is unavailable"}).waitFor();
    await ephemeral.locator("#home").click();
    assert.ok(await ephemeral.evaluate(() => !dispatchEvent(new Event("beforeunload",{cancelable:true}))));
    console.log("Offline library actions, hiding and restoring, DOCX attachment and memory-only draft protection passed.");
  } finally {
    await browser.close();
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
