// Exercise real IndexedDB metadata, library paging, cross-tab search, saves and repeated navigation.
const assert=require("node:assert/strict");
const path=require("node:path");
const {pathToFileURL}=require("node:url");
const {browserType,offlinePage}=require("./test_offline.cjs");

async function main(){
  const browser=await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER||undefined});
  try {
    const page=await offlinePage(browser);
    page.setDefaultTimeout(20000);
    await page.goto(pathToFileURL(path.resolve(process.argv[2])).href);
    await page.locator("#status").filter({hasText:"Локальная библиотека"}).waitFor();
    await page.evaluate(async()=>{
      const tx=database.transaction(["library","contents"],"readwrite");
      for(let i=0;i<2000;i++){
        const id=DocModel.uuid(),model=emptyDocument();
        tx.objectStore("library").put({id,title:"Sample "+i,source:"glyph",time:1700000000000+i,preview:"Research",revision:1});
        tx.objectStore("contents").put({model},id);
      }
      await new Promise((resolve,reject)=>{tx.oncomplete=resolve;tx.onabort=()=>reject(tx.error);});
    });
    await page.reload();
    await page.locator(".doc-card").first().waitFor();
    assert.equal(await page.locator(".doc-card").count(),48);
    await page.locator("#more-documents").click();
    assert.equal(await page.locator(".doc-card").count(),96);
    await page.locator("#search").fill("Sample 1777");
    assert.equal(await page.locator(".doc-card").count(),1);
    const pack=await page.evaluate(async()=>{
      const model=JSON.parse(new TextDecoder().decode(await glyphCodec(5,new TextEncoder().encode(
        Array.from({length:300},(_,i)=>"Journal entry "+i).join("\n")))));
      model.tabs=model.blocks.map((block,i)=>({id:DocModel.uuid(),name:"Notebook "+i,start:block.id,depth:i%5}));
      model.active_tab=model.tabs[0].id;
      return Array.from(await glyphCodec(6,new TextEncoder().encode(JSON.stringify(model))));
    });
    await page.locator("#file").setInputFiles({name:"Scale.glyph",mimeType:"application/octet-stream",buffer:Buffer.from(pack)});
    await page.locator("#title").filter({visible:true}).waitFor();
    await page.locator("#tab-filter").fill("Notebook 299");
    await page.getByRole("button",{name:"Notebook 299",exact:true}).click();
    assert.match(await page.locator("#sheet").innerText(),/Journal entry 299/);
    await page.locator("#sheet").click();await page.keyboard.press("End");
    for(let i=0;i<100;i++) await page.keyboard.insertText("x");
    await page.locator("#status").filter({hasText:"Сохранено в этом браузере"}).waitFor();
    for(let i=0;i<20;i++){
      await page.locator("#home").click();
      await page.locator("#search").fill("Scale");
      await page.locator(".doc-card").first().click();
      await page.locator("#sheet").waitFor();
    }
    const result=await page.evaluate(()=>docTabs.snapshot());
    assert.equal(result.tabs.length,300);
    assert.ok(result.blocks.some(b=>b.text.includes("x".repeat(100))));
    console.log("2000 library entries, 300 nested tabs, 100 edits and 20 reopenings passed");
  } finally {await browser.close();}
}
main().catch(e=>{console.error(e);process.exitCode=1;});
