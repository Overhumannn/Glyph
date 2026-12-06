// Open, edit, export, then reopen the actual Word package in the standalone application.
const assert=require("node:assert/strict"),fs=require("node:fs/promises"),path=require("node:path");
const {pathToFileURL}=require("node:url");
const {browserType,offlinePage}=require("./test_offline.cjs");
async function main(){
  const [html,input,output]=process.argv.slice(2);
  const file=input || path.join(__dirname,"../crates/formats/tests/fixtures/structured-word.docx");
  const browser=await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER || undefined});
  try{
    const page=await offlinePage(browser);page.setDefaultTimeout(20000);
    await page.goto(pathToFileURL(path.resolve(html)).href);
    await page.locator("#file").setInputFiles(file);
    await page.locator("#status").filter({hasText:"Сохранено в этом браузере"}).waitFor();
    let block;
    for(let i=0;i<Math.max(1,await page.locator(".tab-link").count());i++){
      if(i) await page.locator(".tab-link").nth(i).click();
      block=page.locator("#sheet > p").filter({hasText:/[A-Za-zА-Яа-я]{3}/}).first();
      if(await block.count()) break;
    }
    assert.ok(await block.count(),"document needs an editable paragraph");
    await block.click();await page.keyboard.press("End");await page.keyboard.insertText(" verified-edit");
    const menu=page.locator("#menus details").filter({has:page.locator("summary",{hasText:"Файл"})});
    await menu.locator("summary").click();
    const pending=page.waitForEvent("download",{timeout:18000});
    await page.getByRole("button",{name:"Скачать Word (.docx)",exact:true}).click();
    let exported;
    try{exported=await pending;}catch(e){throw Error((await page.locator("#status").innerText())+" / "+e.message);}
    const bytes=await fs.readFile(await exported.path());if(output) await fs.writeFile(output,bytes);
    await page.locator("#file").setInputFiles({name:"Reopen.docx",mimeType:"application/vnd.openxmlformats-officedocument.wordprocessingml.document",buffer:bytes});
    await page.waitForFunction(()=>document.querySelector("#title").value==="Reopen");
    assert.ok(await page.evaluate(()=>docTabs.snapshot().blocks.some(b=>b.text.includes("verified-edit"))));
    console.log("Word edit, export and reopening passed, bytes =",bytes.length);
  }finally{await browser.close();}
}
main().catch(e=>{console.error(e);process.exitCode=1;});
