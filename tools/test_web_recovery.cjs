const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {browserType} = require("./test_offline.cjs");

const input = process.argv[2];
const hosted = /^https?:\/\//u.test(input);
const url = hosted ? input : pathToFileURL(path.resolve(input)).href;
const launchOptions = {headless:true,executablePath:process.env.GLYPH_TEST_BROWSER || undefined};
const contextOptions = {offline:!hosted,acceptDownloads:true};
const status = (page,text) => page.locator("#status").filter({hasText:text}).waitFor();
const card = (page,name) => page.getByRole("button",{name,exact:true});
const action = (page,name) => page.getByRole("menuitem",{name,exact:true}).click();
const section = (page,name) => page.locator('[data-section="'+name+'"]').click();
const dialog = page => page.locator("#dialog");

async function configure(context,failure="unavailable") {
  context.setDefaultTimeout(18000);
  context.on("request",request => {
    if (/^https?:/u.test(request.url())) {
      assert.ok(hosted && request.isNavigationRequest() && request.method()==="GET" && request.url()===url,
        "A document action attempted a network request");
    }
  });
  await context.addInitScript(failure => {
    if (failure==="unavailable") Object.defineProperty(globalThis,"indexedDB",{
      get() { throw new DOMException("IndexedDB unavailable","SecurityError"); }
    });
    if (failure==="quota") {
      const transaction=IDBDatabase.prototype.transaction;
      IDBDatabase.prototype.transaction=function(stores,mode,...options) {
        if (mode==="readwrite") throw new DOMException("Quota exhausted","QuotaExceededError");
        return transaction.call(this,stores,mode,...options);
      };
    }
    const setItem=Storage.prototype.setItem;
    Storage.prototype.setItem=function(key,value) {
      if (globalThis.rejectStoragePrefix && key.startsWith(globalThis.rejectStoragePrefix)) {
        throw new DOMException("Quota exhausted","QuotaExceededError");
      }
      return setItem.call(this,key,value);
    };
  },failure);
}

async function libraryPage(context) {
  const page=await context.newPage();
  await page.goto(url);
  await status(page,"Local library");
  return page;
}

async function makeDocument(page,name) {
  await page.locator("#file").setInputFiles({
    name:name+".txt",mimeType:"text/plain",buffer:Buffer.from("First saved revision.")
  });
  await status(page,"Backup saved in this browser");
  return page.evaluate(() => active.id);
}

async function append(page,text) {
  await page.evaluate(text => {
    const version=active.version;
    sheet.focus();
    const range=document.createRange();
    range.selectNodeContents(sheet.lastElementChild);
    range.collapse(false);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    if (!document.execCommand("insertText",false,text) || active.version===version) {
      throw new Error("The editor did not register the test edit");
    }
  },text);
}

function backup(page,id) {
  return page.evaluate(id => {
    const entry=readRecoveryEntry(id);
    return {bytes:entry ? localStorage.getItem(entry.key) : null,meta:entry?.meta};
  },id);
}

async function delayStorageVisibility(page) {
  await page.evaluate(() => {
    const getItem=Storage.prototype.getItem, key=Storage.prototype.key;
    const entries=new Map(Array.from({length:localStorage.length},(_,index) => {
      const name=localStorage.key(index);
      return [name,localStorage.getItem(name)];
    }));
    const names=Array.from(entries.keys());
    // Keep reads on the previous revision while writes still go to real browser storage.
    Storage.prototype.key=function(index) { return this===localStorage ? names[index] ?? null : key.call(this,index); };
    Storage.prototype.getItem=function(name) { return this===localStorage ? entries.get(name) ?? null : getItem.call(this,name); };
    globalThis.restoreStorageReads=() => { Storage.prototype.key=key; Storage.prototype.getItem=getItem; };
  });
}

async function menu(page,name) {
  await page.locator(".doc-tile").filter({has:card(page,name)}).locator(".doc-more").click();
}

async function rename(page,oldName,newName) {
  await menu(page,oldName);
  await action(page,"Rename…");
  await dialog(page).getByRole("textbox").fill(newName);
}

async function recoverAfterExit(context,failure) {
  const page=await libraryPage(context);
  const name="Draft after "+failure;
  await makeDocument(page,name);
  await page.reload();
  await card(page,name).click();
  await page.locator("#sheet").getByText("First saved revision.").waitFor();
  await append(page," Recovered from a quick exit.");
  assert.ok(await page.evaluate(() => rescueBeforeExit()));
  await page.reload();
  await page.locator("#sheet").getByText(/Recovered from a quick exit/).waitFor();
}

async function metadataAcrossTabs(context) {
  const editor=await libraryPage(context);
  const id=await makeDocument(editor,"Shared draft");
  const other=await libraryPage(context);
  const recordAfterEdit=async text => {
    await append(editor,text);
    await status(editor,"Backup saved in this browser");
    const record=await backup(editor,id);
    assert.ok(record.bytes.includes(text.trim()));
    return record.bytes;
  };

  // The open dialog or menu keeps its old card while the other tab saves.
  await rename(other,"Shared draft","Renamed draft");
  let original=await recordAfterEdit(" Saved before rename.");
  await dialog(other).getByRole("button",{name:"Save",exact:true}).click();
  await status(other,"Title updated");
  assert.equal((await backup(other,id)).bytes,original);
  await menu(other,"Renamed draft");
  original=await recordAfterEdit(" Saved before hide.");
  await action(other,"Hide from recents");
  await status(other,"Hidden from recents");
  assert.equal((await backup(other,id)).bytes,original);
  await section(other,"hidden");
  await menu(other,"Renamed draft");
  original=await recordAfterEdit(" Saved before favorite.");
  await action(other,"Add to favorites");
  await status(other,"Added to favorites");
  assert.equal((await backup(other,id)).bytes,original);
  await menu(other,"Renamed draft");
  original=await recordAfterEdit(" Saved before trash.");
  await action(other,"Move to Trash…");
  await dialog(other).getByRole("button",{name:"Move to Trash",exact:true}).click();
  await status(other,"Document moved to Glyph Trash");
  assert.ok((await backup(other,id)).meta.trashed);
  await section(other,"trash");
  await menu(other,"Renamed draft");
  await action(other,"Restore");
  await status(other,"Document restored");
  await other.reload();
  const restored=await backup(other,id);
  assert.equal(restored.bytes,original);
  assert.equal(restored.meta.title,"Renamed draft");
  assert.equal(restored.meta.starred,true);
  assert.equal(restored.meta.hidden,true);
  assert.ok(!restored.meta.trashed);
  await section(other,"hidden");
  await card(other,"Renamed draft").click();
  await other.locator("#sheet").getByText(/Saved before trash/).waitFor();
}

async function conflictsAndDeletion(context) {
  const first=await libraryPage(context);
  const id=await makeDocument(first,"Concurrent draft");
  const second=await libraryPage(context);
  await card(second,"Concurrent draft").click();
  const revision=await first.evaluate(() => active.revision);
  await second.waitForFunction(({id,revision}) => active?.id===id && active.revision===revision && active.store==="recovery",{id,revision});
  await Promise.all([first,second].map(delayStorageVisibility));
  try {
    await Promise.all([append(first," Changes from tab A."),append(second," Changes from tab B.")]);
    await Promise.all([first,second].map(page => page.waitForFunction(() =>
      active.version>0 && active.saved===active.version && active.store==="recovery")));
  } finally {
    await Promise.all([first,second].map(page => page.evaluate(() => restoreStorageReads())));
  }
  await second.waitForFunction(() => readRecoveryEntries().size===2);
  const copies=await second.evaluate(() => navigator.locks.request("glyph.recovery",() => Array.from(readRecoveryEntries().values())));
  assert.equal(copies.length,2);
  assert.ok(copies.some(entry => entry.content.blocks[0].text.includes("tab A")));
  assert.ok(copies.some(entry => entry.content.blocks[0].text.includes("tab B")));
  assert.ok(copies.some(entry => entry.meta.title.endsWith("(recovery copy)")));

  const writer=copies.find(entry => entry.meta.id===id).content.blocks[0].text.includes("tab A") ? first : second;
  const library=await libraryPage(context);
  await menu(library,"Concurrent draft");
  await action(library,"Move to Trash…");
  await dialog(library).getByRole("button",{name:"Move to Trash",exact:true}).click();
  await status(library,"Document moved to Glyph Trash");
  await section(library,"trash");
  await menu(library,"Concurrent draft");
  await action(library,"Delete permanently…");
  await dialog(library).getByRole("button",{name:"Delete permanently",exact:true}).click();
  await status(library,"Copy deleted from this browser");
  await append(writer," Kept after deletion.");
  await writer.waitForFunction(() => active.version>1 && active.saved===active.version && active.store==="recovery");
  assert.deepEqual(await backup(library,id),{bytes:null,meta:undefined});
  await library.waitForFunction(id => Array.from(readRecoveryEntries().values())
    .some(entry => entry.meta.id!==id && entry.content.blocks[0].text.includes("Kept after deletion")),id);
}

async function failedWrites(context,disableLocks) {
  const creator=await libraryPage(context);
  const id=await makeDocument(creator,"Saved draft");
  await creator.locator("#home").click();
  if (disableLocks) {
    await context.addInitScript(() => Object.defineProperty(navigator,"locks",{value:undefined}));
  }
  const page=await libraryPage(context);
  const existing=await backup(page,id);
  if (!disableLocks) await page.evaluate(() => {globalThis.rejectStoragePrefix=recoveryMetadataPrefix;});
  await rename(page,"Saved draft","Uncommitted title");
  await dialog(page).getByRole("button",{name:"Save",exact:true}).click();
  await status(page,disableLocks ? "Shared recovery storage cannot be updated safely" : "Recovery storage could not save");
  assert.deepEqual(await backup(page,id),existing);
  await dialog(page).getByRole("textbox").press("Escape");
  await dialog(page).waitFor({state:"hidden"});
  await card(page,"Saved draft").click();
  await page.locator("#sheet").getByText("First saved revision.").waitFor();
  if (!disableLocks) await page.evaluate(() => {globalThis.rejectStoragePrefix=draftPrefix;});
  await append(page," Unsaved local edit.");
  await status(page,"Download a copy to keep this draft");
  const retained=await backup(page,id);
  // Opening the draft can update its recent timestamp while the document stays intact.
  assert.ok(retained.meta.time>=existing.meta.time);
  assert.deepEqual(retained,{...existing,meta:{...existing.meta,time:retained.meta.time}});
  assert.equal(await page.evaluate(() => rescueBeforeExit()),disableLocks);
  if (!disableLocks) assert.ok(await page.evaluate(() => !dispatchEvent(new Event("beforeunload",{cancelable:true}))));
  const download=page.waitForEvent("download");
  await page.locator("#download").click();
  const bytes=await fs.readFile(await (await download).path());
  assert.ok(await page.evaluate(async bytes => DocModel.decode.decode(await glyphCodec(1,Uint8Array.from(bytes)))
    .includes("Unsaved local edit."),Array.from(bytes)));
  if (disableLocks) {
    await page.reload();
    await page.locator("#sheet").getByText(/Unsaved local edit/).waitFor();
  }
}

async function migrateAcrossRestart() {
  const root=path.resolve(os.tmpdir());
  const profile=await fs.mkdtemp(path.join(root,"glyph-recovery-"));
  const name="Legacy Ω draft";
  const id="3fae0aa1-27bd-415d-a701-fab1a9fc2a90";
  try {
    let context=await browserType.launchPersistentContext(profile,{...launchOptions,...contextOptions});
    try {
      await configure(context);
      const page=await libraryPage(context);
      await page.evaluate(async ({id,name}) => {
        const meta={id,title:name,source:"txt",type:"document",time:Date.now(),revision:1,starred:false};
        const content=JSON.parse(DocModel.decode.decode(await glyphCodec(5,DocModel.utf8.encode("A v0.1.0 recovery record."))));
        localStorage.setItem(legacyDraftPrefix+id,JSON.stringify({meta,content}));
      },{id,name});
      await page.reload();
      await rename(page,name,name+" renamed");
      await dialog(page).getByRole("button",{name:"Save",exact:true}).click();
      await status(page,"Title updated");
      await card(page,name+" renamed").click();
      await page.locator("#sheet").getByText("A v0.1.0 recovery record.").waitFor();
      await append(page," Updated after migration.");
      await status(page,"Backup saved in this browser");
      assert.ok(await page.evaluate(id => readRecoveryEntry(id)?.key.startsWith(draftPrefix),id));
    } finally { await context.close(); }
    context=await browserType.launchPersistentContext(profile,{...launchOptions,...contextOptions});
    try {
      await configure(context);
      const page=await libraryPage(context);
      await card(page,name+" renamed").click();
      await page.locator("#sheet").getByText(/A v0.1.0 recovery record. Updated after migration/).waitFor();
      assert.equal((await backup(page,id)).meta.revision,2);
    } finally { await context.close(); }
  } finally {
    if (path.dirname(path.resolve(profile))===root && path.basename(profile).startsWith("glyph-recovery-")) {
      await fs.rm(profile,{recursive:true,force:true,maxRetries:3});
    }
  }
}

async function run() {
  const browser=await browserType.launch(launchOptions);
  try {
    for (const [test,failure] of [
      [context => recoverAfterExit(context,"unavailable")],
      [context => recoverAfterExit(context,"quota"),"quota"],
      [metadataAcrossTabs],[conflictsAndDeletion],
      [context => failedWrites(context,false)],[context => failedWrites(context,true)]
    ]) {
      const context=await browser.newContext(contextOptions);
      try { await configure(context,failure); await test(context); }
      finally { await context.close(); }
    }
  } finally { await browser.close(); }
  await migrateAcrossRestart();
  console.log("Recovery passed for blocked and quota-limited IndexedDB, stale metadata, conflicts, deletion, failed writes, missing locks, migration and browser restart.");
}

run().catch(error => {console.error(error);process.exitCode=1;});
