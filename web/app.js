"use strict";
const $ = id => document.getElementById(id);
let sheet = $("sheet");
const themeNames = ["system","light","dark","sepia","cyberpunk"];
let active = null, library = [], section = "all", filter = "", bookmark = null, painted = null;
let database, timer, saveQueue = Promise.resolve(), pdfUrl = null;
const memory = readRecoveryEntries();
const volatileDrafts = new Set();
const operations = {glyph:1, docx:2, doc:3, pdf:4, txt:5};
const emptyDocument = () => ({blocks:[{id:DocModel.uuid(), kind:"body", text:"", runs:[]}]});
function button(label, action, title) {
  const node = document.createElement("button");
  node.type = "button";
  node.textContent = label;
  if (title) { node.title = title; node.setAttribute("aria-label",title); }
  node.addEventListener("click", () => safely(action));
  return node;
}
function status(text, error=false) {
  $("status").textContent = text;
  $("status").parentElement.classList.toggle("error",error);
}
async function safely(action) {
  try { await action(); }
  catch (error) { status(String(error.message || error),true); }
}
function request(req) {
  return new Promise((resolve,reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}
async function openDatabase() {
  const req = indexedDB.open("GlyphWorkspace",1);
  req.onupgradeneeded = () => {
    req.result.createObjectStore("library",{keyPath:"id"});
    req.result.createObjectStore("contents");
  };
  database = await request(req);
  database.onversionchange = () => { database.close(); database=null; };
}
async function listDocuments() {
  const entries = new Map();
  if (database) {
    try { for (const meta of await request(database.transaction("library").objectStore("library").getAll())) entries.set(meta.id,meta); }
    catch { database.close(); database=null; }
  }
  for (const id of memory.keys()) if (!volatileDrafts.has(id)) memory.delete(id);
  for (const [id,entry] of readRecoveryEntries()) if (!volatileDrafts.has(id)) memory.set(id,entry);
  for (const [id,entry] of memory) entries.set(id,entry.meta);
  library=Array.from(entries.values());
}
async function storeDocument(doc, item, content) {
  if (!database || doc.store==="recovery" || doc.store==="memory") return storeBackup(doc,item,content);
  try { return await new Promise((resolve,reject) => {
    const next = {...item};
    const tx = database.transaction(["library","contents"],"readwrite");
    const index = tx.objectStore("library");
    const lookup = index.get(item.id);
    let copied = false;
    lookup.onsuccess = () => {
      const current = lookup.result;
      if ((current && (current.trashed || current.revision !== doc.revision)) || (!current && doc.store==="database")) {
        makeRecoveryCopy(next);
        copied = true;
      } else if (current) {
        retainLibraryMetadata(next,current);
      }
      next.revision = (copied ? 0 : current?.revision || 0) + 1;
      index.put(next);
      tx.objectStore("contents").put(content,next.id);
    };
    tx.oncomplete = () => resolve({meta:next,store:"database",copied});
    tx.onabort = tx.onerror = () => reject(tx.error || new Error("Could not save the draft"));
  }); } catch {
    // The transaction left the previous revision intact. Recovery keeps the edit independently.
    return storeBackup(doc,item,content);
  }
}

function retainLibraryMetadata(item,current) {
  Object.assign(item,{title:current.title,starred:current.starred,hidden:current.hidden});
}

function makeRecoveryCopy(item) {
  item.id=DocModel.uuid();
  item.title+=" (recovery copy)";
  item.hidden=false;
}

function storeBackup(doc,item,content) {
  const commit = coordinated => {
    const previous = coordinated && doc.store==="recovery" ? readRecoveryEntry(item.id) : null;
    const current = previous?.meta;
    let copied = doc.store==="database" || (doc.store==="recovery" &&
      (!current || current.trashed || current.revision!==doc.revision || previous.key!==doc.recoveryKey));
    if (copied) makeRecoveryCopy(item);
    else if (current) retainLibraryMetadata(item,current);
    item.revision = (copied ? 0 : doc.revision || 0) + 1;
    const key = coordinated ? writeRecovery(item,content,copied ? undefined : previous?.key) : null;
    if (!key && current && !copied) {
      // Keep the last durable revision separately from a draft that still needs downloading.
      makeRecoveryCopy(item);
      copied = true;
    }
    if (key) volatileDrafts.delete(item.id);
    else volatileDrafts.add(item.id);
    memory.set(item.id,{meta:item,content});
    return {meta:item,store:key ? "recovery" : "memory",key,copied};
  };
  return withRecoveryLock(() => commit(true),() => commit(false));
}

function savedStatus(store,copied=false) {
  if (store==="memory") status(memoryWarning,true);
  else if (copied) status("Saved in this browser as a recovery copy");
  else status(store==="recovery" ? "Backup saved in this browser" : "Saved in this browser");
}

function saveCurrent() {
  clearTimeout(timer); timer=null;
  const doc = active;
  if (!doc || (doc.saved===doc.version && !doc.pendingMetadata)) return saveQueue;
  const version = doc.version;
  const patch = doc.pendingMetadata;
  doc.pendingMetadata = null;
  if (patch) doc.metadataWrites=(doc.metadataWrites || 0)+1;
  const content = doc.saved===version ? null : doc.type==="pdf" ? doc.bytes : docTabs.snapshot();
  const snapshot = {
    title:doc.title,type:doc.type,starred:doc.starred,hidden:doc.hidden,source:doc.source,time:Date.now(),
    pdfSourceId:doc.pdfSourceId,importWarning:doc.importWarning
  };
  if (content) {
    const text = doc.type==="pdf" ? doc.title : content.blocks.slice(0,9).map(b => b.text).join("\n");
    snapshot.preview = text.slice(0,450);
  }
  const task = saveQueue.catch(() => {}).then(async () => {
    let copied = false;
    if (doc.saved < version) {
      const result = await storeDocument(doc,{...snapshot,id:doc.id},content);
      const {meta,store} = result;
      copied = result.copied;
      if (doc.id!==meta.id && doc.title===snapshot.title) {
        doc.title=meta.title;
        if (patch?.title) patch.title=meta.title;
        if (active===doc) {
          $("title").value=meta.title;
          document.title=meta.title+" — Glyph";
        }
      }
      doc.id=meta.id;
      doc.revision=meta.revision;
      doc.hidden=meta.hidden;
      doc.store=store;
      doc.recoveryKey=result.key;
      doc.saved=version;
    }
    if (patch) {
      try { await persistLibraryMetadata(doc.id,meta => ({...meta,...patch})); }
      catch {
        const remaining = Object.entries(patch).filter(([field,value]) => doc[field]===value);
        if (remaining.length) doc.pendingMetadata={...Object.fromEntries(remaining),...doc.pendingMetadata};
        if (active===doc) status("Document details could not be saved. Download a copy to keep your changes.",true);
        return;
      } finally { doc.metadataWrites--; }
    }
    if (active===doc && doc.version===version && !doc.pendingMetadata && !doc.metadataWrites) savedStatus(doc.store,copied);
  });
  saveQueue = task.catch(() => {});
  return task;
}
function changed(content=true) {
  if (!active) return;
  if (content && active.type === "document") { tabsEdited(); DocModel.schedulePages(sheet); }
  active.version++;
  scheduleSave();
  if (active.type !== "pdf") updateCount();
}
function scheduleSave() {
  status("Saving…");
  if (!timer) timer = setTimeout(() => safely(saveCurrent),350);
}
function changeActiveMetadata(patch) {
  Object.assign(active,patch);
  active.pendingMetadata={...active.pendingMetadata,...patch};
  scheduleSave();
}
function updateCount() {
  const text = sheet.innerText.trim();
  $("word-count").textContent = text ? "Words: " + text.split(/\s+/u).length : "Words: 0";
}
function setScreen(name) {
  $("import-warning").textContent = name === "workspace" ? active?.importWarning || "" : "";
  $("import-warning").hidden = !$("import-warning").textContent;
  closeDocumentMenu(false);
  for (const id of ["library","workspace","pdf"]) $(id).hidden = id !== name;
  $("doc-title").hidden = name === "library";
  $("download").hidden = name !== "workspace";
  $("original-pdf").hidden = name !== "workspace" || !active?.pdfSourceId;
  $("word-count").textContent = "";
  document.title = name === "library" ? "Glyph" : active.title + " — Glyph";
}
function releasePdf() {
  if (pdfUrl) {
    $("pdf-pages").removeAttribute("src");
    URL.revokeObjectURL(pdfUrl);
    pdfUrl = null;
  }
}
const libraryDate = new Intl.DateTimeFormat("en",{dateStyle:"medium"});
function documentTile(item) {
  const card = button("", () => item.trashed ? showDocumentMenu(item,card) : openRecent(item));
  card.className = "doc-card";
  card.setAttribute("aria-label",item.title);
  const source = item.source || (item.type === "pdf" ? "pdf" : "glyph");
  const cover = createPreview(item,source);
  const caption = document.createElement("div"); caption.className = "caption";
  const title = document.createElement("strong"); title.textContent = item.title; title.title = item.title;
  const detail = document.createElement("div"); detail.className = "card-details";
  const format = document.createElement("span"); format.className = "file-type";
  format.dataset.type = source; format.textContent = source.toUpperCase();
  const date = document.createElement("time");
  const opened = new Date(item.time);
  if (Number.isFinite(opened.valueOf())) {
    date.dateTime = opened.toISOString();
    date.textContent = libraryDate.format(opened);
  }
  if (item.starred) {
    const favorite = document.createElement("span"); favorite.className = "card-star";
    favorite.textContent = "★"; favorite.title = "Favorite";
    detail.append(favorite);
  }
  detail.append(format,date);
  caption.append(title,detail);
  card.append(cover,caption);
  return libraryTile(item,card);
}

function renderCards() {
  const headings = {all:"Your workspace",recent:"Recent documents",favorites:"Favorites",hidden:"Hidden documents",trash:"Trash"};
  $("section-heading").textContent = headings[section];
  $("quick").hidden = section !== "all";
  $("collection-heading").hidden = section !== "all";
  closeDocumentMenu(false);
  const items = library.filter(item => {
    if (!item.title.toLocaleLowerCase().includes(filter)) return false;
    if (section === "trash") return item.trashed;
    if (item.trashed) return false;
    if (section === "hidden") return item.hidden;
    if (section === "favorites") return item.starred;
    return !item.hidden;
  }).sort((a,b) => b.time - a.time);
  clearPreviewObservers();
  $("cards").replaceChildren();
  let offset=0;
  const more=$("more-documents");
  const appendBatch=() => {
    const fragment=document.createDocumentFragment();
    const end=Math.min(items.length,offset+48);
    for (;offset<end;offset++) fragment.append(documentTile(items[offset]));
    const next=fragment.querySelector(".doc-card");
    $("cards").append(fragment);
    more.hidden=offset>=items.length;
    return next;
  };
  more.onclick=()=>{const first=appendBatch();first?.focus({preventScroll:true});};
  appendBatch();
  const emptyMessages = {trash:"Trash is empty.",hidden:"No hidden documents.",favorites:"Star a document to add it here."};
  $("empty").textContent = items.length ? "" : filter ? "No matching documents." : emptyMessages[section] || "Create a document or open a file.";
  document.querySelectorAll("[data-section]").forEach(node => node.setAttribute("aria-pressed",String(node.dataset.section === section)));
}
async function home() {
  await saveCurrent();
  active = null; docTabs = null; closeFind(false); bookmark = null; painted = null;
  releasePdf();
  setScreen("library");
  await refreshLibrary();
  if (volatileDrafts.size) status(memoryWarning,true);
  else status(database ? "Local library" : "Local library · backup storage");
}
async function refreshLibrary() {
  await listDocuments();
  if (!active) renderCards();
}
let returnToPdfCopy;
function showDocument(meta,content,isNew,store=null) {
  releasePdf(); bookmark = null; painted = null;
  active = {...meta,store,version:0,saved:isNew ? -1 : 0};
  if (active.id !== returnToPdfCopy?.sourceId) returnToPdfCopy = null;
  $("title").value = active.title;
  updateStar();
  if (active.type === "pdf") {
    $("edit-pdf").textContent = returnToPdfCopy ? "Return to text copy" : "Make an editable text copy";
    docTabs = null; closeFind(false);
    active.bytes = content;
    pdfUrl = URL.createObjectURL(new Blob([content],{type:"application/pdf"}));
    $("pdf-pages").src = pdfUrl;
    setScreen("pdf");
  } else {
    setScreen("workspace");
    openTabs(content);
    $("desk").scrollTop = 0;
    updateCount(); sheet.focus();
    const first = Array.from(sheet.children).find(node => node.textContent.trim() || node.querySelector("img")) || sheet.firstChild;
    const range = document.createRange(); range.setStart(first,0); range.collapse(true);
    selectRange(range);
    if (first !== sheet.firstChild && sheet.dataset.paper) {
      const desk = $("desk");
      desk.scrollTop += first.getBoundingClientRect().top - desk.getBoundingClientRect().top - 24;
    }
    syncToolbar();
  }
  if (isNew) status("Document opened");
  else savedStatus(store);
}
function fresh(title,type,source) { return {id:DocModel.uuid(), title, type, source, starred:false, revision:0}; }
async function newDocument() {
  await saveCurrent();
  showDocument(fresh("New document","document","glyph"),emptyDocument(),true);
  await saveCurrent();
}
async function openRecent(item) {
  await saveCurrent();
  let {meta,content,store,key} = await readLibraryCopy(item.id);
  let needsSave = meta.emergency;
  if (meta.type !== "pdf" && !content.tabs?.length && glyphImportGuides.some(g => g.blocks === content.blocks.length)) {
    content = JSON.parse(DocModel.decode.decode(await glyphCodec(9,DocModel.utf8.encode(JSON.stringify(content)))));
    needsSave = true;
  }
  showDocument(meta,content,false,store);
  active.recoveryKey=key;
  if (needsSave) {
    changed(false);
    await saveCurrent();
  } else {
    await persistLibraryMetadata(meta.id,current => ({...current,time:Date.now()}));
  }
}
let openRequest = 0;
async function openFile(file) {
  if (!file) return;
  const order = ++openRequest;
  if (file.size > 128 * 1024 * 1024) throw new Error("The maximum file size is 128 MiB");
  const extension = file.name.split(".").pop().toLowerCase();
  if (!operations[extension]) throw new Error("Choose DOCX, DOC, PDF, TXT or Glyph");
  status("Opening " + file.name + "…");
  const bytes = new Uint8Array(await file.arrayBuffer());
  let content = bytes, importWarning = "";
  if (extension === "pdf") {
    if (!DocModel.decode.decode(bytes.subarray(0,1024)).includes("%PDF-")) throw new Error("The file is missing a PDF header");
  } else if (extension === "docx") {
    const [model, flags] = JSON.parse(DocModel.decode.decode(await glyphCodec(10,bytes)));
    content = model;
    const structures = [
      flags.tables && "tables",
      flags.headers_footers && "headers and footers",
      flags.notes && "footnotes",
      flags.revisions && "tracked changes"
    ].filter(Boolean);
    if (structures.length) importWarning = "Retained in the original Word layout: " + structures.join(", ");
  } else {
    content = JSON.parse(DocModel.decode.decode(await glyphCodec(operations[extension],bytes)));
  }
  if (order !== openRequest) return;
  await saveCurrent();
  const meta = fresh(file.name.replace(/\.[^.]+$/,"") || file.name,extension === "pdf" ? "pdf" : "document",extension);
  if (importWarning) meta.importWarning = importWarning;
  showDocument(meta,content,true);
  await saveCurrent();
}
function download(bytes, name, type) {
  const url = URL.createObjectURL(new Blob([bytes],{type}));
  const link = document.createElement("a");
  link.href = url; link.download = name.replace(/[<>:"/\\|?*\u0000-\u001f]/g,"_"); link.click();
  setTimeout(() => URL.revokeObjectURL(url),60000);
}
async function exportFile(ext) {
  if (!active) return;
  const title = active.title;
  if (active.type === "pdf") { download(active.bytes,title + ".pdf","application/pdf"); return; }
  const model = docTabs.snapshot();
  if (ext === "pdf") { window.print(); return; }
  if (ext === "txt") { download(continuousModel(model).blocks.map(block => block.text).join("\n"),title + ".txt","text/plain;charset=UTF-8"); return; }
  const bytes = await glyphCodec(ext === "glyph" ? 6 : 7,DocModel.utf8.encode(JSON.stringify(model)));
  download(bytes,title + "." + ext,ext === "glyph" ? "application/octet-stream" : "application/vnd.openxmlformats-officedocument.wordprocessingml.document");
  status("File copy ready");
}
async function editPdf() {
  const doc = active;
  if (returnToPdfCopy?.sourceId === doc.id) {
    await listDocuments();
    const copy = library.find(item => item.id === returnToPdfCopy.copyId && !item.trashed);
    if (copy) { await openRecent(copy); return; }
  }
  status("Extracting text…");
  let bytes;
  try { bytes = await glyphCodec(4,doc.bytes.slice()); }
  catch (error) {
    if (String(error.message).includes("no extractable text")) throw new Error("This PDF has no text layer. Open its scanned pages in the viewer.");
    throw error;
  }
  if (active !== doc) return;
  await saveCurrent();
  const copy = {...fresh(doc.title + " — text copy","document","glyph"), pdfSourceId:doc.id};
  showDocument(copy,JSON.parse(DocModel.decode.decode(bytes)),true);
  await saveCurrent();
}
function updateStar() {
  $("favorite").textContent = active.starred ? "★" : "☆";
  $("favorite").setAttribute("aria-pressed",String(active.starred));
}
function selectRange(range) {
  const selection = getSelection();
  selection.removeAllRanges(); selection.addRange(range);
  bookmark = range.cloneRange();
}
function restore() {
  sheet.focus({preventScroll:true});
  if (bookmark && sheet.contains(bookmark.commonAncestorContainer)) selectRange(bookmark);
}
function selectedBlocks() {
  const range = getSelection()?.rangeCount ? getSelection().getRangeAt(0) : bookmark;
  if (!range) return [];
  return Array.from(sheet.children).filter(node => range.intersectsNode(node));
}
function command(name,value) {
  if (name === "undo" || name === "redo") { undoTab(name === "redo"); return; }
  restore(); rememberEdit();
  document.execCommand(name,false,value);
  syncToolbar(); changed();
}
function changeParagraph(update) {
  restore(); rememberEdit();
  for (const node of selectedBlocks()) update(node);
  DocModel.markers(sheet); syncToolbar(); changed();
}
function pointSize(value) {
  const points = Math.max(6,Math.min(96,Number(value) || 13));
  command("fontSize","7");
  for (const node of sheet.querySelectorAll("font[size='7']")) {
    node.style.fontSize = points + "pt"; node.removeAttribute("size");
  }
  $("size").value = points;
  changed();
}
function syncToolbar() {
  if (!active || active.type === "pdf" || !sheet.contains(getSelection()?.anchorNode)) return;
  for (const node of $("toolbar").querySelectorAll("[data-format]")) node.setAttribute("aria-pressed",String(document.queryCommandState(node.dataset.format)));
  const anchor = getSelection().anchorNode;
  const element = anchor.nodeType === Node.TEXT_NODE ? anchor.parentElement : anchor;
  const block = selectedBlocks()[0];
  if (!element || !block) return;
  const css = getComputedStyle(element);
  $("size").value = Math.round(parseFloat(css.fontSize) * 0.75 * 2) / 2;
  $("kind").value = ["P","H1","H2","H3","H4"].includes(block.tagName) ? block.tagName.toLowerCase() : "p";
  const family = css.fontFamily.split(",")[0].replace(/["']/g,"").trim();
  if (!Array.from($("font").options).some(opt => opt.value === family)) $("font").add(new Option(family,family));
  $("font").value = family;
}
function panel(title,build) {
  $("dialog-title").textContent = title; $("dialog-body").replaceChildren();
  build($("dialog-body"));
  if (!$("dialog").open) $("dialog").showModal();
}
function textInput(placeholder,value="") {
  const input = document.createElement("input"); input.placeholder = placeholder; input.setAttribute("aria-label",placeholder); input.value = value; return input;
}
function addLink() {
  panel("Insert link",body => {
    const input = textInput("https://…");
    body.append(input,button("Insert",() => {
      const href = input.value.trim();
      if (!DocModel.safeLink(href)) { input.setCustomValidity("Enter an https, http, or mailto link"); input.reportValidity(); return; }
      $("dialog").close(); restore();
      if (getSelection().isCollapsed) {
        const link = document.createElement("a"); link.href = href; link.textContent = href;
        command("insertHTML",link.outerHTML);
      } else command("createLink",href);
    }));
    input.oninput = () => input.setCustomValidity(""); input.focus();
  });
}
function comments() {
  restore(); const block = selectedBlocks()[0]; if (!block) return;
  panel("Paragraph comments",body => {
    const notes = JSON.parse(block.dataset.comments || "[]");
    const store = () => { rememberEdit(); if (notes.length) block.dataset.comments = JSON.stringify(notes); else delete block.dataset.comments; changed(); };
    notes.forEach((text,index) => {
      const row = document.createElement("div"); const p = document.createElement("p"); p.textContent = text;
      row.append(p,button("Delete",() => { notes.splice(index,1); store(); $("dialog").close(); })); body.append(row);
    });
    const input = textInput("Comment"); input.maxLength = 1500;
    body.append(input,button("Add",() => { if (input.value.trim() && notes.length < 200) { notes.push(input.value.trim()); store(); $("dialog").close(); } }));
  });
}
async function insertPicture(file) {
  if (!file) return;
  if (!["image/png","image/jpeg"].includes(file.type) || file.size > 8 * 1024 * 1024) throw new Error("Choose a PNG or JPEG up to 8 MiB");
  const reader = new FileReader();
  const src = await new Promise((resolve,reject) => { reader.onload = () => resolve(reader.result); reader.onerror = () => reject(reader.error); reader.readAsDataURL(file); });
  const img = new Image(); img.src = src; await img.decode();
  if (img.naturalWidth * img.naturalHeight > 20000000) throw new Error("The image exceeds 20 megapixels");
  img.alt = file.name; img.dataset.width = img.naturalWidth; img.dataset.height = img.naturalHeight;
  command("insertHTML",img.outerHTML);
}
function pictureOptions() {
  restore(); const image = selectedBlocks()[0]?.querySelector("img");
  if (!image) { status("Place the cursor in the paragraph with the image"); return; }
  panel("Image options",body => {
    const alt = textInput("Description",image.alt), width = textInput("Width in points",parseFloat(image.style.width) || "");
    width.type = "number"; width.min = "12"; width.max = "540";
    body.append(alt,width,button("Apply",() => {
      rememberEdit(); image.alt = alt.value.slice(0,250); image.style.width = width.value ? Math.min(540,Math.max(12,Number(width.value))) + "pt" : "";
      changed(); $("dialog").close();
    }),button("Remove image",() => { rememberEdit(); image.remove(); changed(); $("dialog").close(); }));
  });
}

let snippets = [];
try { snippets = JSON.parse(localStorage.getItem("glyph.snippets") || "[]"); } catch {}
function storeSnippets(items) {
  if (!Array.isArray(items) || items.length > 32) throw new Error("The library can store up to 32 snippets");
  const names = new Set();
  for (const item of items) {
    if (typeof item?.name !== "string" || !item.name.trim() || DocModel.utf8.encode(item.name).length > 120 ||
        typeof item.text !== "string" || !item.text.trim() || DocModel.utf8.encode(item.text).length > 2048) throw new Error("Use a name up to 120 bytes and text up to 2 KiB");
    if (names.has(item.name)) throw new Error("That snippet name is already in use");
    names.add(item.name);
  }
  localStorage.setItem("glyph.snippets",JSON.stringify(items)); snippets = items;
}
function textSnippets() {
  restore();
  const selection = getSelection().toString();
  panel("Text snippets",body => {
    for (const [index,item] of snippets.entries()) {
      const row = document.createElement("div");
      row.append(button(item.name,() => { $("dialog").close(); command("insertText",item.text); }),
        button("×",() => { storeSnippets(snippets.filter((_,idx) => idx !== index)); row.remove(); },"Remove snippet"));
      body.append(row);
    }
    if (selection) {
      const name = textInput("Name for selected text");
      body.append(name,button("Save selection",() => {
        storeSnippets([...snippets,{name:name.value.trim(),text:selection}]); $("dialog").close(); status("Snippet saved");
      }));
    } else {
      const note = document.createElement("p"); note.textContent = "Select text in the document to create a snippet."; body.append(note);
    }
  });
}

function adjustIndent(delta) {
  changeParagraph(node => { node.style.marginLeft = Math.max(0,Math.min(300,(parseFloat(node.style.marginLeft) || 0) + delta)) + "pt"; });
}
function list(kind) {
  changeParagraph(node => {
    if (node.dataset.list === kind) delete node.dataset.list;
    else node.dataset.list = kind;
  });
}
function paint() {
  restore(); const anchor = getSelection().anchorNode;
  if (!anchor) return;
  if (!painted) {
    const css = getComputedStyle(anchor.nodeType === Node.TEXT_NODE ? anchor.parentElement : anchor);
    painted = {family:css.fontFamily.split(",")[0], size:parseFloat(css.fontSize) * .75,
      bold:document.queryCommandState("bold"), italic:document.queryCommandState("italic"), underline:document.queryCommandState("underline")};
    status("Select other text and click the format tool again");
  } else {
    const source = painted; painted = null;
    command("fontName",source.family); pointSize(source.size);
    for (const key of ["bold","italic","underline"]) if (document.queryCommandState(key) !== source[key]) command(key);
  }
}
function buildTools() {
  const menus = [
    ["File",[["New document",newDocument],["Open…",() => $("file").click()],["Save Glyph file",() => exportFile("glyph")],["Download Word (.docx)",() => exportFile("docx")],["Download text",() => exportFile("txt")],["Print or save as PDF",() => exportFile("pdf")]]],
    ["Edit",[["Undo",() => command("undo")],["Redo",() => command("redo")],["Find and replace",findText],["Select all",() => { restore(); const range = document.createRange(); range.selectNodeContents(sheet); selectRange(range); }]]],
    ["View",[["Toggle ruler",() => { $("ruler").hidden = !$("ruler").hidden; }],["Toggle toolbar",() => { $("toolbar").hidden = !$("toolbar").hidden; }]]],
    ["Insert",[["Link",addLink],["Tables and page text…",editWordLayout],["Image",() => $("picture-file").click()],["Comment",comments],["Page break",() => changeParagraph(node => { if (node.dataset.pageBreak) delete node.dataset.pageBreak; else node.dataset.pageBreak = "true"; })]]],
    ["Format",[["Bold",() => command("bold")],["Italic",() => command("italic")],["Underline",() => command("underline")],["Strikethrough",() => command("strikeThrough")],["Copy formatting",paint],["Clear formatting",() => command("removeFormat")],["Image options",pictureOptions]]],
    ["Tools",[["Command search",() => commandSearch()],["Check spelling",() => { sheet.spellcheck = !sheet.spellcheck; status(sheet.spellcheck ? "Browser spelling is on" : "Browser spelling is off"); }],["Word count",() => { updateCount(); status($("word-count").textContent); }]]],
    ["Extensions",[["Text snippets",textSnippets],["Import snippets (.json)",() => $("snippet-file").click()]]],
    ["Help",[["Keyboard shortcuts",() => panel("Keyboard shortcuts",body => {
      const text = document.createElement("p"); text.textContent = "Ctrl+O — open a file\nCtrl+S — save a Glyph file\nCtrl+P — print or save as PDF\nCtrl+B / I / U — formatting\nCtrl+K — link\nCtrl+F — find and replace"; body.append(text);
    })]]],
    ["Share",[["Download a Word copy",() => exportFile("docx")],["Save a PDF copy",() => exportFile("pdf")]]]
  ];
  function commandSearch() {
    panel("Command search",body => {
      const input = textInput("Command name"), options = document.createElement("div");
      const show = () => {
        options.replaceChildren();
        const matches = menus.flatMap(([,entries]) => entries).filter(([label]) => label !== "Command search" && label.toLocaleLowerCase().includes(input.value.trim().toLocaleLowerCase())).slice(0,8);
        for (const [label, action] of matches) options.append(button(label,() => { $("dialog").close(); return action(); }));
      };
      input.oninput = show;
      input.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); options.querySelector("button")?.click(); } };
      body.append(input,options); show(); input.focus();
    });
  }
  for (const [label,entries] of menus) {
    const group = document.createElement("details"), summary = document.createElement("summary"), items = document.createElement("div");
    summary.textContent = label; items.className = "menu-items"; group.name = "editor-menus";
    for (const [name,action] of entries) items.append(button(name,() => { group.open = false; return action(); }));
    group.append(summary,items); $("menus").append(group);
  }
  const tools = $("toolbar");
  function tool(label,icon,action,mark) {
    const control = button(icon,action,label);
    if (mark) { control.dataset.format = mark; control.setAttribute("aria-pressed","false"); }
    control.onmousedown = event => event.preventDefault();
    tools.append(control); return control;
  }
  function select(id,label,options,action) {
    const control = document.createElement("select"); control.id = id; control.title = label; control.setAttribute("aria-label",label);
    for (const option of options) control.add(new Option(option[0],option[1]));
    control.onchange = () => safely(() => action(control.value)); tools.append(control); return control;
  }
  function gap() { const item = document.createElement("span"); item.className = "bar-gap"; tools.append(item); }
  tool("Undo","↶",() => command("undo")); tool("Redo","↷",() => command("redo"));
  tool("Print","⎙",() => exportFile("pdf")); tool("Copy formatting","▧",paint); gap();
  select("zoom","Zoom",["75","90","100","125","150","200"].map(n => [n+"%",n]),n => { $("sheet-wrap").style.zoom = n / 100; }).value = "100";
  select("kind","Paragraph style",[["Body text","p"],["Title","h1"],["Heading 1","h2"],["Heading 2","h3"],["Heading 3","h4"]],tag => command("formatBlock",tag));
  select("font","Font",["Georgia","Arial","Calibri","Times New Roman","Segoe UI","Verdana","Courier New"].map(s => [s,s]),value => command("fontName",value));
  tool("Decrease size","−",() => pointSize(Number($("size").value)-1));
  const fontSize = document.createElement("input"); fontSize.id = "size"; fontSize.type = "number"; fontSize.min = "6"; fontSize.max = "96"; fontSize.step = ".5";
  fontSize.setAttribute("aria-label","Font size"); fontSize.value = "13"; fontSize.onchange = () => pointSize(fontSize.value);
  fontSize.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); fontSize.blur(); } }; tools.append(fontSize);
  tool("Increase size","+",() => pointSize(Number($("size").value)+1)); gap();
  tool("Bold","B",() => command("bold"),"bold").style.fontWeight = "bold";
  tool("Italic","I",() => command("italic"),"italic").style.fontStyle = "italic";
  tool("Underline","U",() => command("underline"),"underline").style.textDecoration = "underline";
  function colorTool(name,label,cmd,value) {
    const wrap = document.createElement("label"), input = document.createElement("input"); wrap.title = name; wrap.append(label);
    input.type = "color"; input.value = value; input.setAttribute("aria-label",name); input.onchange = () => command(cmd,input.value);
    wrap.append(input); tools.append(wrap);
  }
  colorTool("Text color","A","foreColor","#302b37"); colorTool("Highlight color","▰","hiliteColor","#ffe16a");
  tool("Insert link","↗",addLink); tool("Add comment","✎",comments); tool("Insert image","▣",() => $("picture-file").click()); gap();
  select("alignment","Alignment",[["Left","left"],["Center","center"],["Right","right"],["Justify","justify"]],v => changeParagraph(node => { node.style.textAlign = v; }));
  select("lines","Line spacing",["1","1.15","1.5","2"].map(value => [value+" ↕",value]),v => changeParagraph(node => { node.style.lineHeight = String(v * 1.35); }));
  tool("Checklist","☑",() => list("checklist")); tool("Bulleted list","• ≡",() => list("bullet")); tool("Numbered list","1. ≡",() => list("numbered"));
  tool("Decrease indent","⇤",() => adjustIndent(-18)); tool("Increase indent","⇥",() => adjustIndent(18)); tool("Clear formatting","T×",() => command("removeFormat"));
  for (let n = 0; n <= 20; n++) { const tick = document.createElement("span"); tick.textContent = n; $("ruler").append(tick); }
  $("ruler").onmousedown = event => {
    event.preventDefault();
    const rect = $("ruler").getBoundingClientRect(), zoom = Number($("zoom").value) / 100;
    const padding = parseFloat(getComputedStyle(sheet).paddingLeft);
    const indent = Math.min(300,Math.max(0,Math.round(((event.clientX - rect.left)/zoom - padding) * .75)));
    changeParagraph(node => { node.style.marginLeft = indent + "pt"; });
  };
}

$("home").onclick = () => safely(home);
$("new").onclick = () => safely(newDocument);
$("open").onclick = () => $("file").click();
$("file").onchange = () => { const file = $("file").files[0]; $("file").value = ""; safely(() => openFile(file)); };
$("picture-file").onchange = () => { const file = $("picture-file").files[0]; $("picture-file").value = ""; safely(() => insertPicture(file)); };
$("snippet-file").onchange = () => {
  const file = $("snippet-file").files[0]; $("snippet-file").value = "";
  safely(async () => {
    if (!file) return;
    if (file.size > 131072) throw new Error("The maximum snippet pack size is 128 KiB");
    const items = JSON.parse(await file.text());
    if (!Array.isArray(items) || !items.length) throw new Error("The pack must contain an array of snippets");
    storeSnippets([...snippets,...items]); status("Snippet pack added");
  });
};
$("download").onclick = () => safely(() => exportFile("glyph"));
$("edit-pdf").onclick = () => safely(editPdf);
$("original-pdf").onclick = () => safely(async () => {
  const copy = active;
  await saveCurrent();
  await listDocuments();
  const source = library.find(item => item.id === copy.pdfSourceId && !item.trashed);
  if (!source) throw new Error("The original PDF is missing from the library");
  returnToPdfCopy = {sourceId:source.id, copyId:copy.id};
  await openRecent(source);
});
window.addEventListener("resize",() => DocModel.schedulePages(sheet));
document.fonts.addEventListener("loadingdone",() => DocModel.schedulePages(sheet));
$("save-pdf").onclick = () => safely(() => exportFile("pdf"));
$("favorite").onclick = () => { changeActiveMetadata({starred:!active.starred}); updateStar(); };
$("title").oninput = () => {
  if (!active) return;
  changeActiveMetadata({title:$("title").value.trim() || "New document"});
  document.title=active.title+" — Glyph";
};
$("search").oninput = () => { filter = $("search").value.trim().toLocaleLowerCase(); renderCards(); };
document.querySelectorAll("[data-section]").forEach(node => node.onclick = () => { section = node.dataset.section; renderCards(); });
function applyTheme(theme) {
  if (!themeNames.includes(theme)) theme = "system";
  document.documentElement.dataset.theme = theme; $("theme").value = theme;
}
try { applyTheme(localStorage.getItem("glyph.theme")); } catch { applyTheme("system"); }
$("theme").onchange = () => { applyTheme($("theme").value); try { localStorage.setItem("glyph.theme",$("theme").value); } catch {} };
document.addEventListener("selectionchange",() => {
  const selection = getSelection();
  if (active && active.type !== "pdf" && selection.rangeCount && sheet.contains(selection.anchorNode) && sheet.contains(selection.focusNode)) {
    bookmark = selection.getRangeAt(0).cloneRange(); syncToolbar();
  }
});
$("sheet-wrap").addEventListener("beforeinput",event => {
  if (!sheet.contains(event.target)) return;
  if (event.inputType === "historyUndo" || event.inputType === "historyRedo") {
    event.preventDefault(); undoTab(event.inputType === "historyRedo");
  } else { rememberEdit(event.inputType || "command"); }
});
$("sheet-wrap").addEventListener("input",event => {
  if (sheet.contains(event.target)) { historyChanged(); DocModel.markers(sheet); changed(); }
});
$("sheet-wrap").addEventListener("paste",event => {
  if (!sheet.contains(event.target)) return;
  event.preventDefault(); rememberEdit(); document.execCommand("insertText",false,event.clipboardData.getData("text/plain"));
});
$("sheet-wrap").addEventListener("click",event => {
  const block = event.target.closest("[data-list]");
  if (block && ["checklist","checked"].includes(block.dataset.list) && event.clientX - block.getBoundingClientRect().left < 24) {
    rememberEdit(); block.dataset.list = block.dataset.list === "checked" ? "checklist" : "checked"; DocModel.markers(sheet); changed();
  }
});
$("add-tab").onclick = () => addTab();
$("tab-filter").oninput = renderTabList;
$("tab-filter").onkeydown = event => {
  if (event.key === "Enter") {
    event.preventDefault();
    $("tab-list").querySelector(".tab-link")?.click();
  } else if (event.key === "Escape") {
    event.preventDefault(); $("tab-filter").value = ""; renderTabList(); restore();
  }
};
$("find-document").onclick = findText;
$("find-close").onclick = () => closeFind();
$("find-query").oninput = $("find-scope").onchange = () => {
  currentHit = null; globalThis.CSS?.highlights?.delete("glyph-match"); renderFind();
};
$("find-next").onclick = () => stepHit(1);
$("find-prev").onclick = () => stepHit(-1);
$("find-query").onkeydown = event => {
  if (event.key === "Enter") { event.preventDefault(); stepHit(event.shiftKey ? -1 : 1); }
};
$("replace-all").onclick = replaceDocumentMatches;
document.addEventListener("dragover",event => event.preventDefault());
document.addEventListener("drop",event => { event.preventDefault(); const file = event.dataTransfer.files[0]; if (file) safely(() => openFile(file)); });
document.addEventListener("click",event => { if (!event.target.closest("#menus")) document.querySelectorAll("#menus details[open]").forEach(node => { node.open = false; }); });
document.addEventListener("keydown",event => {
  if (event.key === "Escape" && !$("find-bar").hidden && !$("dialog").open) { event.preventDefault(); closeFind(); return; }
  if (event.key === "Escape") document.querySelectorAll("#menus details[open]").forEach(node => { node.open=false; });
  if (!(event.ctrlKey || event.metaKey) || event.altKey || $("dialog").open) return;
  const key = event.key.toLowerCase();
  if (active?.type === "document" && sheet.contains(event.target) && (key === "z" || key === "y")) {
    event.preventDefault(); undoTab(key === "y" || event.shiftKey); return;
  }
  if (active?.type === "document" && (key === "pageup" || key === "pagedown")) {
    event.preventDefault(); const n = docTabs.items.length; switchTab((docTabs.index+(key === "pageup" ? n-1 : 1))%n); return;
  }
  if (key === "o") { event.preventDefault(); $("file").click(); }
  else if (active && key === "s") { event.preventDefault(); safely(() => exportFile(active.type === "pdf" ? "pdf" : "glyph")); }
  else if (active?.type === "document" && (key === "k" || key === "f")) { event.preventDefault(); if (key === "k") addLink(); else findText(); }
});
document.addEventListener("visibilitychange",() => { if (document.hidden) safely(saveCurrent); });
function refreshIdleLibrary() {
  if (!active && $("document-menu").hidden && !$("dialog").open) safely(refreshLibrary);
}
window.addEventListener("focus",refreshIdleLibrary);
window.addEventListener("storage",event => {
  if (event.key===null || event.key.startsWith("glyph.recovery.")) refreshIdleLibrary();
});
window.addEventListener("pagehide",rescueBeforeExit);
window.addEventListener("beforeunload",event => {
  const rescued = rescueBeforeExit();
  if ((active && (active.version!==active.saved || active.pendingMetadata || active.metadataWrites) && !rescued) ||
      Array.from(volatileDrafts).some(id => !rescued || id!==active.id)) {
    safely(saveCurrent);event.preventDefault();event.returnValue="";
  }
});
buildTools();
document.execCommand("defaultParagraphSeparator",false,"p");
safely(async () => { try { await openDatabase(); } catch { database = null; } await home(); const recovered=library.filter(m=>m.emergency).sort((a,b)=>b.time-a.time)[0]; if(recovered) await openRecent(recovered); });
