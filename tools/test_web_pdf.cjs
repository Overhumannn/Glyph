// Exercise offline PDF opening, original bytes, and text-copy navigation.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType,offlinePage} = require("./test_offline.cjs");

async function main() {
  const browser = await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try {
    const page = await offlinePage(browser);
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    await page.locator("#status").filter({hasText:"Локальная библиотека"}).waitFor();
    const file = path.join(__dirname,"../crates/formats/tests/fixtures/positioned-words.pdf");
    await page.locator("#file").setInputFiles(file);
    await page.locator("#pdf").waitFor();
    await page.waitForFunction(() => document.querySelector("#pdf-pages").src.startsWith("blob:"));
    const download = page.waitForEvent("download");
    await page.locator("#save-pdf").click();
    assert.deepEqual(await fs.readFile(await (await download).path()),await fs.readFile(file));
    await page.locator("#edit-pdf").click();
    await page.locator("#sheet").filter({hasText:"First heading"}).waitFor();
    assert.match(await page.locator("#sheet").innerText(), /Separate words form the same sentence/);
    await page.locator("#original-pdf").click();
    await page.locator("#pdf").waitFor();
    await page.locator("#edit-pdf").click();
    await page.locator("#sheet").filter({hasText:"Page three"}).waitFor();
    console.log("Original PDF bytes, offline text extraction and return to the editor passed");
  } finally { await browser.close(); }
}
main().catch(error => {console.error(error);process.exitCode=1;});
