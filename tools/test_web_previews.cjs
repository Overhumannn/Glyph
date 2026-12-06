// The library shows styled document content and an offline raster of the first PDF page.
const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType, offlinePage} = require("./test_offline.cjs");

async function main() {
  const browser = await browserType.launch({headless:true, executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try {
    const page = await offlinePage(browser,{viewport:{width:1200,height:820}});
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    await page.locator("#status").filter({hasText:"Local library"}).waitFor();
    const files = path.resolve(__dirname,"../crates/formats/tests/fixtures");
    for (const file of ["structured-word.docx","positioned-words.pdf"]) {
      await page.locator("#file").setInputFiles(path.join(files,file));
      await page.locator("#status").filter({hasText:"Saved in this browser"}).waitFor();
      await page.locator("#home").click();
    }
    const pdf = page.getByRole("button",{name:"positioned-words",exact:true}).locator(".thumb-image");
    await pdf.waitFor();
    const size = await pdf.evaluate(img => [img.naturalWidth,img.naturalHeight]);
    assert.ok(size.every(n=>n>0 && n<=420),size.join(" × "));
    const word = page.getByRole("button",{name:"structured-word",exact:true});
    await word.locator(".thumb-sheet").filter({hasText:"Merged header"}).waitFor();
    await page.locator("#theme").selectOption("dark");
    assert.equal(await word.locator(".thumb-sheet").evaluate(sheet => getComputedStyle(sheet).backgroundColor),"rgb(255, 253, 250)");
    const paper = await word.locator(".thumb").boundingBox();
    const card = await word.boundingBox();
    assert.ok(paper.width > card.width * .8, "The preview should fill the card");
    await page.locator("#list-view").click();
    assert.equal(await page.locator(".thumb-sheet").count(),0);
    await page.locator("#list-view").click();
    await pdf.waitFor();
    await word.click();
    await page.locator("#sheet").filter({hasText:"Merged header"}).waitFor();
    console.log("Offline PDF thumbnails, styled Word preview, view toggle and document opening passed");
  } finally {
    await browser.close();
  }
}
main().catch(error=>{console.error(error);process.exitCode=1;});
