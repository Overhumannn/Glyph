// Measure the packaged shell and two actual conversions on the same bytes.
const {readFile}=require("node:fs/promises");
const {pathToFileURL}=require("node:url");
const path=require("node:path");
const {browserType,offlinePage}=require("./test_offline.cjs");
(async()=>{
  const [html,docx]=process.argv.slice(2);
  const bytes=(await readFile(docx)).toString("base64");
  const browser=await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER||undefined});
  const samples=[];
  try{
    for(let i=0;i<5;i++){
      const page=await offlinePage(browser);
      await page.goto(pathToFileURL(path.resolve(html)).href);
      await page.locator("#status").filter({hasText:"Локальная библиотека"}).waitFor();
      samples.push(await page.evaluate(async(data)=>{
        const bytes=Uint8Array.from(atob(data), c=>c.charCodeAt(0));
        const second=bytes.slice();
        const shell=performance.getEntriesByType("navigation")[0].domContentLoadedEventEnd;
        const start=performance.now(),word=await glyphCodec(2,bytes),cold=performance.now()-start;
        const warm=performance.now();await glyphCodec(2,second);
        return {shell_ms:shell,worker_and_docx_ms:cold,second_docx_ms:performance.now()-warm,
                blocks:JSON.parse(new TextDecoder().decode(word)).blocks.length};
      },bytes));
      await page.context().close();
    }
    console.log(JSON.stringify(samples,null,2));
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});