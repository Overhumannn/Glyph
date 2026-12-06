// Profile the actual offline WASM worker. Export only call-frame names and sample weights.
const fs=require("node:fs/promises");
const path=require("node:path");
const {pathToFileURL}=require("node:url");
const {browserType,offlinePage}=require("./test_offline.cjs");

async function main(){
  const [html,word,output]=process.argv.slice(2);
  const data=(await fs.readFile(word)).toString("base64");
  const browser=await browserType.launch({headless:true,executablePath:process.env.GLYPH_TEST_BROWSER||undefined});
  try{
    const page=await offlinePage(browser);
    await page.goto(pathToFileURL(path.resolve(html)).href);
    const exercise=async(loops)=>page.evaluate(async({data,loops})=>{
      const base=Uint8Array.from(atob(data),x=>x.charCodeAt(0));
      for(let i=0;i<loops;i++) await glyphCodec(2,base.slice());
    },{data,loops});
    await exercise(1);
    const outer=await browser.newBrowserCDPSession();
    const targets=await outer.send("Target.getTargets",{filter:[{type:"worker"}]});
    const worker=targets.targetInfos.find(t=>t.url.startsWith("blob:"));
    if(!worker) throw Error("WASM worker unavailable to profiler");
    const {sessionId}=await outer.send("Target.attachToTarget",{targetId:worker.targetId,flatten:false});
    const pending=new Map();let next=0;
    outer.on("Target.receivedMessageFromTarget",({sessionId:id,message})=>{
      if(id!==sessionId)return;
      const reply=JSON.parse(message);
      if(!pending.has(reply.id))return;
      const {resolve,reject}=pending.get(reply.id);pending.delete(reply.id);
      if(reply.error)reject(Error(reply.error.message));else resolve(reply.result);
    });
    function command(method){
      const id=++next;
      return new Promise((resolve,reject)=>{
        pending.set(id,{resolve,reject});
        outer.send("Target.sendMessageToTarget",{sessionId,message:JSON.stringify({id,method})}).catch(reject);
      });
    }
    await command("Profiler.enable");await command("Profiler.start");
    await exercise(60);
    const {profile}=await command("Profiler.stop");
    const weights=profile.timeDeltas,ids=new Map(),parents=new Map();
    const frames=profile.nodes.map((n,i)=>{
      ids.set(n.id,i);for(const child of n.children||[])parents.set(child,n.id);
      const name=n.callFrame.functionName || (n.callFrame.url.startsWith("wasm:")?"WASM":"(anonymous)");
      return {name:name.replace(/[\\/].*/,"").slice(0,150)||"(anonymous)"};
    });
    const samples=profile.samples.map(id=>{
      const stack=[];while(id!==undefined){stack.push(ids.get(id));id=parents.get(id);}
      return stack.reverse();
    });
    const endValue=weights.reduce((n,x)=>n+x,0);
    const file={exporter:"Glyph worker benchmark",shared:{frames},profiles:[{type:"sampled",name:"60 warm DOCX conversions",unit:"microseconds",startValue:0,endValue,samples,weights}]};
    await fs.writeFile(output,JSON.stringify(file));
    console.log(samples.length+" CPU samples across 60 synthetic Word imports");
  }finally{await browser.close();}
}
main().catch(e=>{console.error(e);process.exitCode=1;});
