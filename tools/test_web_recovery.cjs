const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType,offlinePage}=require("./test_offline.cjs");

async function run() {
  const browser=await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try {
    const url=pathToFileURL(path.resolve(process.argv[2])).href;
    for(const failure of ["unavailable","quota"]) {
      const page=await offlinePage(browser);
      await page.addInitScript(failure=>{
        if(failure==="unavailable") Object.defineProperty(globalThis,"indexedDB",{get(){throw new DOMException("Unavailable","SecurityError");}});
        else {
          const transaction=IDBDatabase.prototype.transaction;
          IDBDatabase.prototype.transaction=function(stores,mode,...options) {
            if(mode==="readwrite") throw new DOMException("Quota exhausted","QuotaExceededError");
            return transaction.call(this,stores,mode,...options);
          };
        }
      },failure);
      await page.goto(url);await page.locator("#new").click();
      await page.locator("#sheet").click();await page.keyboard.insertText("Recovered after "+failure);
      await page.locator("#status").filter({hasText:"Backup saved in this browser"}).waitFor();
      await page.reload();
      await page.locator(".doc-card").first().click();await page.locator("#sheet").getByText("Recovered after "+failure).waitFor();
      // Close before the delayed primary transaction runs. A complete secondary record must exist synchronously.
      await page.locator("#sheet").click();await page.keyboard.press("End");await page.keyboard.insertText(" immediate");
      assert.ok(await page.evaluate(()=>rescueBeforeExit()));
      await page.reload();await page.locator("#sheet").getByText(/immediate/).waitFor();
      await page.close();
    }
    console.log("Recovery passed with IndexedDB disabled, simulated quota failure, reload and an immediate tab exit.");
  }finally{await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
