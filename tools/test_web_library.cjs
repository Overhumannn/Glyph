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
    await status.filter({ hasText: "Локальная библиотека" }).waitFor();
    for (const name of ["Первая", "Вторая"]) {
      await page.locator("#file").setInputFiles({
        name: name + ".txt", mimeType: "text/plain", buffer: Buffer.from(name + " — текст документа"),
      });
      await status.filter({ hasText: "Сохранено в этом браузере" }).waitFor();
      await page.locator("#home").click();
      await status.filter({ hasText: "Локальная библиотека" }).waitFor();
    }
    const tile = name => page.locator(".doc-tile").filter({
      has: page.locator("strong").and(page.getByText(name, { exact: true })),
    });
    const menu = page.locator("#document-menu");
    const action = name => menu.getByRole("menuitem", { name, exact: true }).click();
    const dialog = page.locator("#dialog");
    await tile("Первая").locator(".doc-card").click({ button: "right" });
    await action("Переименовать…");
    await dialog.getByRole("textbox").fill("Проект");
    await dialog.getByRole("button", { name: "Сохранить" }).click();
    await tile("Проект").waitFor();
    await page.locator("#list-view").click();
    await tile("Проект").locator(".doc-card").press("Shift+F10");
    await action("Создать копию");
    await tile("Проект (копия)").waitFor();
    await tile("Проект").locator(".doc-more").click();
    await action("Отправить…");
    await dialog.getByRole("button", { name: "Выбрать получателя…" }).click();
    await page.waitForFunction(() => Boolean(window.testAttachment));
    const shared = await page.evaluate(async () => {
      const { name, bytes } = window.testAttachment;
      const opened = JSON.parse(new TextDecoder().decode(await glyphCodec(2, Uint8Array.from(bytes))));
      return { name, text: JSON.stringify(opened) };
    });
    assert.equal(shared.name, "Проект.docx");
    assert(shared.text.includes("Первая — текст документа"));
    await tile("Проект (копия)").locator(".doc-card").click({ button: "right" });
    await action("В корзину…");
    await dialog.getByRole("button", { name: "В корзину", exact: true }).click();
    await tile("Проект (копия)").waitFor({ state: "detached" });
    await page.locator('[data-section="trash"]').click();
    await tile("Проект (копия)").locator(".doc-more").click();
    await action("Восстановить");
    await tile("Проект (копия)").waitFor({ state: "detached" });
    await page.locator('[data-section="all"]').click();
    await tile("Проект (копия)").waitFor();
    assert.equal(await page.locator(".doc-tile").count(), 3);
    // Keep the import warning with the saved copy as the user moves between screens.
    const structuredWord = path.join(__dirname, "../crates/formats/tests/fixtures/structured-word.docx");
    await page.locator("#file").setInputFiles(structuredWord);
    const importWarning = page.locator("#import-warning");
    await importWarning.filter({hasText:"исходной разметке Word"}).waitFor();
    assert.match(await importWarning.innerText(), /колонтитулы/);
    await status.filter({hasText:"Сохранено в этом браузере"}).waitFor();
    await page.locator("#home").click();
    await tile("structured-word").locator(".doc-card").click();
    await importWarning.filter({hasText:"колонтитулы"}).waitFor();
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
    await ephemeral.locator("#status").filter({hasText:"Черновик в памяти"}).waitFor();
    await ephemeral.locator("#home").click();
    assert.ok(await ephemeral.evaluate(() => !dispatchEvent(new Event("beforeunload",{cancelable:true}))));
    console.log("Offline library actions, DOCX attachment, restore and memory-only draft protection passed.");
  } finally {
    await browser.close();
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
