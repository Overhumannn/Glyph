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
    const word = page.getByRole("button",{name:"structured-word",exact:true});
    const pdfCard = page.getByRole("button",{name:"positioned-words",exact:true});
    async function openFile(file) {
      await page.locator("#file").setInputFiles(path.join(files,file));
      await page.locator("#status").filter({hasText:"Saved in this browser"}).waitFor();
      await page.locator("#home").click();
    }
    async function portraitCard(card) {
      const frame = await card.boundingBox();
      const cover = await card.locator(".cover").boundingBox();
      const paper = await card.locator(".thumb").boundingBox();
      const title = await card.locator(".caption").boundingBox();
      assert.ok(frame.width <= 215 && cover.height > cover.width * 1.2,"The card must stay portrait");
      assert.ok(frame.width - paper.width <= 2.5,"Paper must reach the card border");
      assert.ok(title.y >= cover.y + cover.height - 1,"The title must sit below the preview");
      return frame.width;
    }
    await openFile("structured-word.docx");
    await word.locator(".thumb-sheet").filter({hasText:"Merged header"}).waitFor();
    const single = await portraitCard(word);
    await openFile("positioned-words.pdf");
    const pdf = pdfCard.locator(".thumb-image");
    await pdf.waitFor();
    const size = await pdf.evaluate(img => [img.naturalWidth,img.naturalHeight]);
    assert.ok(size.every(n=>n>0 && n<=420),size.join(" × "));
    await word.locator(".thumb-sheet").filter({hasText:"Merged header"}).waitFor();
    await page.locator("#theme").selectOption("dark");
    assert.equal(await word.locator(".thumb-sheet").evaluate(sheet => getComputedStyle(sheet).backgroundColor),"rgb(255, 253, 250)");
    assert.equal(await portraitCard(word),single);
    assert.equal(await portraitCard(pdfCard),single);
    await page.setViewportSize({width:390,height:820});
    await portraitCard(word);
    await word.click({button:"right"});
    const menu = page.locator("#document-menu");
    await menu.waitFor();
    await page.locator(".library-main").evaluate(library => { library.scrollTop = 0; });
    await menu.waitFor({state:"hidden"});
    await page.setViewportSize({width:1200,height:820});
    await page.locator("#list-view").click();
    assert.equal(await page.locator(".thumb-sheet").count(),0);
    await page.locator("#list-view").click();
    await pdf.waitFor();
    await word.click();
    await page.locator("#sheet").filter({hasText:"Merged header"}).waitFor();
    console.log("Portrait cards for one and multiple documents, offline previews, list view and opening passed");
  } finally {
    await browser.close();
  }
}
main().catch(error=>{console.error(error);process.exitCode=1;});
