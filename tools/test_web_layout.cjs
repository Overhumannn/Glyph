// Edit real Word structures through the browser controls, then export and reopen offline.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType,offlinePage} = require("./test_offline.cjs");

async function main() {
  const browser = await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try {
    const page = await offlinePage(browser);
    page.setDefaultTimeout(20000);
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    await page.locator("#status").filter({hasText:"Локальная библиотека"}).waitFor();
    const exact = name => page.getByRole("button",{name,exact:true});
    const menu = name => page.locator("#menus summary").getByText(name,{exact:true});
    const layout = async () => {
      await menu("Вставка").click();
      await exact("Таблицы и колонтитулы…").click();
      await exact("Добавить таблицу…").waitFor();
    };
    const update = async (control,field,value) => {
      await layout();
      await exact(control).click();
      await page.getByRole("textbox",{name:field,exact:true}).fill(value);
      await exact("Применить").click();
      await page.locator("#dialog").waitFor({state:"hidden"});
    };
    await page.locator("#new").click();
    await page.locator("#title").fill("Field notebook");
    await page.locator("#sheet").click();
    await page.keyboard.insertText("Field notes");
    await update("Добавить таблицу…","Строки × столбцы (до 12 × 8)","2 × 3");
    await update("Ячейка 2:3","Ячейка 2:3","Water level ✓");
    await update("Верхний колонтитул","Верхний колонтитул","Field research");
    await update("Нижний колонтитул","Нижний колонтитул","December · 2026");
    await menu("Правка").click(); await page.locator("#menus").getByRole("button",{name:"Отменить",exact:true}).click();
    let state = await page.evaluate(() => documentCore(11,docTabs.snapshot()));
    assert.equal(state.footer,"");
    await menu("Правка").click(); await page.locator("#menus").getByRole("button",{name:"Повторить",exact:true}).click();
    state = await page.evaluate(() => documentCore(11,docTabs.snapshot()));
    assert.equal(state.footer,"December · 2026");
    await page.locator("#status").filter({hasText:"Сохранено в этом браузере"}).waitFor();
    await page.reload();
    await page.getByText("Field notebook",{exact:true}).click();
    await menu("Файл").click();
    const download = page.waitForEvent("download");
    await exact("Скачать Word (.docx)").click();
    const file = await download;
    const bytes = await fs.readFile(await file.path());
    if (process.argv[3]) await fs.writeFile(process.argv[3],bytes);
    await page.locator("#file").setInputFiles({name:"Reopen.docx",mimeType:"application/vnd.openxmlformats-officedocument.wordprocessingml.document",buffer:bytes});
    await page.waitForFunction(() => document.querySelector("#title").value === "Reopen");
    state = await page.evaluate(() => documentCore(11,docTabs.snapshot()));
    assert.equal(state.header,"Field research");
    assert.equal(state.footer,"December · 2026");
    assert.equal(state.tables[0][1][2].text,"Water level ✓");
    assert.match(await page.locator("#sheet").innerText(),/Field notes/);
    console.log("Table creation, cell editing, headers, footers, undo, recovery and DOCX reopening passed");
  } finally { await browser.close(); }
}
main().catch(error=>{console.error(error); process.exitCode=1;});
