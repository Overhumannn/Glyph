// Run against the packaged offline HTML with a fresh, headless browser profile.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType, offlinePage} = require("./test_offline.cjs");

async function main() {
  const browser = await browserType.launch({headless:true, executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try {
    const page = await offlinePage(browser,{viewport:{width:1150,height:800}});
    const errors = [];
    page.on("pageerror", e => errors.push(String(e)));
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    const open = label => page.getByRole("button",{name:label,exact:true});
    const sheet = page.locator("#sheet");
    const tabs = page.locator(".tab-link");
    const search = page.locator("#find-query");
    async function rename(name) {
      await open("Rename tab").click();
      await page.getByRole("textbox",{name:"Tab name"}).fill(name);
      await open("Save tab name").click();
    }
    await page.locator("#status").filter({hasText:"Local library"}).waitFor();
    await page.locator("#new").click();
    await open("Tab 1").waitFor();
    await rename("План");
    await sheet.click(); await page.keyboard.insertText("Глава. Пример из первой.");
    await page.locator("#add-tab").click();
    assert.equal(await sheet.innerText().then(t => t.trim()),"");
    await rename("Заметки");
    await sheet.click(); await page.keyboard.insertText("Пример из второй. 📝");
    await page.locator("#add-tab").click(); await rename("Черновик");
    await sheet.click(); await page.keyboard.insertText("Сохранить меня");
    await page.keyboard.press("Control+z");
    assert.equal((await sheet.innerText()).trim(),"");
    await page.keyboard.press("Control+y");
    assert.equal((await sheet.innerText()).trim(),"Сохранить меня");
    await page.locator("#tab-filter").fill("замет");
    assert.deepEqual(await tabs.allTextContents(),["Заметки"]);
    await page.locator("#tab-filter").press("Enter");
    assert.match(await sheet.innerText(),/из второй/);
    await page.keyboard.press("Control+f");
    await search.fill("ПРИМЕР");
    await page.locator("#find-count").filter({hasText:/Matches: 2/}).waitFor();
    await search.press("Enter");
    await page.locator(".tab-row.current .tab-link").filter({hasText:"План"}).waitFor();
    assert.equal(await page.locator("#tab-filter").inputValue(),"");
    await page.waitForFunction(() => CSS.highlights.get("glyph-match")?.values().next().value.toString() === "Пример");
    await search.press("Enter");
    await page.locator(".tab-row.current .tab-link").filter({hasText:"Заметки"}).waitFor();
    await search.press("Shift+Enter");
    await page.locator(".tab-row.current .tab-link").filter({hasText:"План"}).waitFor();
    await page.locator("#find-scope").selectOption("current");
    await page.locator("#find-count").filter({hasText:/1/}).waitFor();
    await search.fill("нет такой строки");
    await page.locator("#find-count").filter({hasText:/No matches/}).waitFor();
    await page.locator("#find-close").click();
    await open("Черновик").click();
    await page.locator("#home").click();
    await page.locator(".doc-card").first().click();
    assert.deepEqual(await tabs.allTextContents(),["План","Заметки","Черновик"]);
    assert.equal((await sheet.innerText()).trim(),"Сохранить меня");
    const downloaded = page.waitForEvent("download");
    await page.locator("#download").click();
    const download = await downloaded;
    assert.ok(download.suggestedFilename().endsWith(".glyph"));
    const file = await download.path();
    if (process.argv[3]) await fs.copyFile(file,process.argv[3]);
    await page.locator("#file").setInputFiles({name:"Из браузера.glyph",mimeType:"application/octet-stream",buffer:await fs.readFile(file)});
    await page.waitForFunction(() => document.querySelector("#title").value === "Из браузера");
    assert.deepEqual(await tabs.allTextContents(),["План","Заметки","Черновик"]);
    assert.equal(await page.locator(".tab-row.current .tab-link").innerText(),"Черновик");
    await open("Заметки").click();
    assert.equal(await sheet.locator(":scope > *").count(),1);
    await page.evaluate(() => window.dispatchEvent(new Event("beforeprint")));
    for (const text of ["План","из первой","Заметки","из второй","Черновик","Сохранить меня"]) {
      assert.ok((await page.locator("#print-document").textContent()).includes(text));
    }
    await page.evaluate(() => window.dispatchEvent(new Event("afterprint")));
    await open("План").click();
    // Locate one phrase across two formatted runs.
    await sheet.evaluate(node => { node.innerHTML="<h2>Глава</h2><p><b>Про</b>верка</p>"; node.dispatchEvent(new InputEvent("input",{bubbles:true})); });
    await page.locator(".tab-heading").filter({hasText:"Глава"}).waitFor();
    await open("Find in document").click();
    await page.locator("#find-scope").selectOption("all");
    await search.fill("проверка"); await search.press("Enter");
    await page.waitForFunction(() => CSS.highlights.get("glyph-match")?.values().next().value?.toString()==="Проверка");
    await search.fill("из второй");
    await page.locator("#find-results .find-hit").filter({hasText:"из второй"}).waitFor();
    await page.locator("#replace-all").evaluate(button => { button.closest("details").open = true; });
    await page.locator("#replacement").fill("✓"); await page.locator("#replace-all").click();
    await page.waitForFunction(() => docTabs.snapshot().blocks.some(block => block.text.includes("✓")));
    await page.locator("#find-close").click(); await open("Заметки").click();
    assert.match(await sheet.innerText(),/✓/);
    await page.keyboard.press("Control+z"); assert.match(await sheet.innerText(),/из второй/);
    await page.setViewportSize({width:390,height:844});
    assert.ok(await page.locator("#add-tab").isVisible());
    assert.ok(await sheet.isVisible());
    await page.locator("#theme").selectOption("cyberpunk");
    assert.equal(await page.locator("html").getAttribute("data-theme"),"cyberpunk");
    if (process.argv[4]) {
      await page.locator("#file").setInputFiles(path.resolve(process.argv[4]));
      await page.waitForFunction(() => document.querySelectorAll(".tab-link").length === 4);
      assert.deepEqual(await tabs.allTextContents(),["План","Заметки","Черновик","Материалы"]);
      assert.match(await sheet.innerText(),/Глава. Нашли из первой/);
      await open("Материалы").click();
      assert.equal((await sheet.innerText()).trim(),"NativeTest");
      const menu = page.locator("#menus details").filter({has:page.locator("summary",{hasText:"File"})});
      for (const [label,extension] of [["Download text","txt"],["Download Word (.docx)","docx"]]) {
        await menu.locator("summary").click();
        const pending = page.waitForEvent("download");
        await open(label).click();
        const exported = await pending;
        const data = await fs.readFile(await exported.path());
        if (extension === "txt") {
          for (const label of ["План","Заметки","Черновик","Материалы","Нашли","NativeTest"]) assert.ok(data.toString("utf8").includes(label));
        } else {
          await page.locator("#file").setInputFiles({name:"Главы.docx",mimeType:"application/octet-stream",buffer:data});
          await page.waitForFunction(() => document.querySelector("#title").value === "Главы");
          assert.deepEqual(await tabs.allTextContents(),["Tab 1"]);
          assert.deepEqual(await page.locator(".tab-heading").allTextContents(),["План","Заметки","Черновик","Материалы"]);
          assert.match(await sheet.innerText(),/NativeTest/);
        }
      }
    }
    assert.deepEqual(errors,[]);
    console.log("Offline tabs, both searches, per-tab undo, library and Glyph round trips, print, mobile and palette passed.");
  } finally { await browser.close(); }
}
main().catch(e => { console.error(e); process.exitCode=1; });
