"use strict";
let menuTrigger;
let menuAnchor;
let listView = false;
try { listView = localStorage.getItem("glyph.libraryList") === "1"; } catch {}

function setListView() {
  document.getElementById("cards").classList.toggle("list",listView);
  const control = document.getElementById("list-view");
  control.textContent = listView ? "Grid" : "List";
  control.setAttribute("aria-label",listView ? "Grid view" : "List view");
  control.setAttribute("aria-pressed",String(listView));
}
setListView();
document.getElementById("list-view").onclick = () => {
  listView = !listView; setListView(); renderCards();
  try { localStorage.setItem("glyph.libraryList",listView ? "1" : "0"); } catch {}
};

function libraryTile(item,card) {
  const tile = document.createElement("article");
  tile.className = "doc-tile"; tile.dataset.id = item.id;
  const more = button("⋯",() => showDocumentMenu(item,more),"Actions for “" + item.title + "”");
  more.className = "doc-more"; more.setAttribute("aria-haspopup","menu");
  tile.oncontextmenu = event => {
    event.preventDefault(); showDocumentMenu(item,more,event.clientX,event.clientY);
  };
  tile.onkeydown = event => {
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault(); showDocumentMenu(item,event.target);
    }
  };
  tile.append(card,more); return tile;
}

function closeDocumentMenu(restore=true) {
  const menu = document.getElementById("document-menu");
  if (menu.hidden) return;
  menu.hidden = true;
  if (menuTrigger) {
    menuTrigger.setAttribute("aria-expanded","false");
    if (restore && menuTrigger.isConnected) menuTrigger.focus({preventScroll:true});
  }
  menuTrigger = null;
  menuAnchor = null;
}

async function readLibraryCopy(id) {
  const temporary = volatileDrafts.has(id);
  const entry = temporary ? memory.get(id) : readRecoveryEntry(id);
  if (entry && !entry.meta.trashed) return {...entry,store:temporary ? "memory" : "recovery"};
  if (!entry && database) {
    const tx = database.transaction(["library","contents"]);
    const [meta,content] = await Promise.all([request(tx.objectStore("library").get(id)),request(tx.objectStore("contents").get(id))]);
    if (meta && !meta.trashed && content) return {meta,content,store:"database"};
  }
  throw new Error("The document is unavailable. Refresh the library.");
}

async function persistLibraryMetadata(id,change) {
  if (volatileDrafts.has(id)) {
    const entry = memory.get(id);
    const meta = change({...entry.meta});
    if (meta) entry.meta=meta;
    else { memory.delete(id); volatileDrafts.delete(id); }
    return {meta,store:"memory"};
  }
  if (!database || readRecoveryEntry(id)) {
    const meta = await changeRecoveryMetadata(id,change);
    return {meta,store:"recovery"};
  }
  return new Promise((resolve,reject) => {
    const tx = database.transaction(["library","contents"],"readwrite");
    const index = tx.objectStore("library");
    const lookup = index.get(id);
    let failure, meta;
    lookup.onsuccess = () => {
      if (!lookup.result) { failure = new Error("The document was already deleted"); tx.abort(); return; }
      try {
        meta = change({...lookup.result});
        if (meta) index.put(meta);
        else { index.delete(id); tx.objectStore("contents").delete(id); }
      } catch (error) { failure=error; tx.abort(); }
    };
    tx.oncomplete = () => resolve({meta,store:"database"});
    tx.onabort = () => reject(failure || tx.error || new Error("Could not update the document"));
  });
}

async function changeLibraryItem(id,change,message) {
  try {
    const {meta,store} = await persistLibraryMetadata(id,change);
    if (meta && store==="memory") status(memoryWarning,true);
    else status(message);
  } finally {
    await refreshLibrary();
  }
}

function renameLibraryItem(item) {
  panel("Rename document",body => {
    const input = textInput("New title",item.title); input.maxLength = 150;
    const apply = async () => {
      if (!input.value.trim()) {input.focus(); return;}
      await changeLibraryItem(item.id,meta => ({...meta,title:input.value.trim()}),"Title updated");
      $("dialog").close();
    };
    input.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); safely(apply); } };
    body.append(input,button("Save",apply)); input.focus(); input.select();
  });
}

async function duplicateLibraryItem(item) {
  const {meta,content}=await readLibraryCopy(item.id);
  const copy={...meta,id:DocModel.uuid(),title:meta.title+" (copy)",starred:false,hidden:false,emergency:false,revision:0,time:Date.now()};
  const {store}=await storeDocument(copy,copy,content);
  await refreshLibrary();
  if (store==="memory") status(memoryWarning,true);
  else status("Copy created");
}

function removeLibraryItem(item) {
  const permanent = Boolean(item.trashed);
  panel(permanent ? "Delete permanently from this browser?" : "Move to Glyph Trash?",body => {
    const label = document.createElement("p"); label.textContent = item.title;
    const cancel=button("Cancel",() => $("dialog").close());
    body.append(label,cancel,button(permanent ? "Delete permanently" : "Move to Trash",async () => {
      await changeLibraryItem(item.id,meta => {
        if (permanent && !meta.trashed) throw new Error("The document was already restored");
        return permanent ? null : {...meta,trashed:Date.now()};
      },permanent ? "Copy deleted from this browser" : "Document moved to Glyph Trash");
      $("dialog").close();
    }));
    cancel.focus();
  });
}

async function shareLibraryItem(item) {
  const {meta,content}=await readLibraryCopy(item.id);
  const pdf=meta.type==="pdf";
  const bytes=pdf ? content : await glyphCodec(7,DocModel.utf8.encode(JSON.stringify(content)));
  const name=meta.title.replace(/[<>:"/\\|?*\u0000-\u001f]/g,"_") + (pdf?".pdf":".docx");
  const type=pdf?"application/pdf":"application/vnd.openxmlformats-officedocument.wordprocessingml.document";
  const file=new File([bytes],name,{type});
  panel("Share document",body => {
    const filename=document.createElement("p"); filename.textContent=file.name; body.append(filename);
    const payload={files:[file]};
    if (navigator.canShare?.(payload)) body.append(button("Choose a recipient…",async () => {
      try { await navigator.share(payload); $("dialog").close(); }
      catch(error) { if(error.name!=="AbortError") status("Choose Download copy to share the file",true); }
    }));
    body.append(button("Download copy",() => {download(file,file.name,file.type);$("dialog").close();status("Copy downloaded");}));
  });
}

function showDocumentMenu(item,trigger,x,y) {
  closeDocumentMenu(false); menuTrigger=trigger; trigger.setAttribute("aria-expanded","true");
  const menu=$("document-menu"); menu.replaceChildren();
  const actions=item.trashed ? [
    ["Restore",() => changeLibraryItem(item.id,meta => {delete meta.trashed; return meta;},"Document restored")],
    ["Delete permanently…",() => removeLibraryItem(item)]
  ] : [
    ["Open",() => openRecent(item)],["Share…",() => shareLibraryItem(item)],
    ["Make a copy",() => duplicateLibraryItem(item)],["Rename…",() => renameLibraryItem(item)],
    [item.starred ? "Remove from favorites" : "Add to favorites",() => changeLibraryItem(item.id,
      meta => ({...meta,starred:!item.starred}),item.starred ? "Removed from favorites" : "Added to favorites")],
    [item.hidden ? "Show in recents" : "Hide from recents",() => changeLibraryItem(item.id,
      meta => ({...meta,hidden:!item.hidden}),item.hidden ? "Shown in recents" : "Hidden from recents")],
    ["Move to Trash…",() => removeLibraryItem(item)]
  ];
  for(const [name,run] of actions) {
    const row=button(name,() => {closeDocumentMenu(); return run();}); row.setAttribute("role","menuitem"); menu.append(row);
  }
  const box=trigger.getBoundingClientRect();
  menuAnchor=box;
  menu.hidden=false; menu.style.left="0";menu.style.top="0";
  menu.style.left=Math.max(4,Math.min(x??box.left,innerWidth-menu.offsetWidth-6))+"px";
  menu.style.top=Math.max(4,Math.min(y??box.bottom,innerHeight-menu.offsetHeight-6))+"px";
  menu.firstElementChild.focus({preventScroll:true});
}

document.getElementById("document-menu").onkeydown=event=>{
  const rows=Array.from(event.currentTarget.children),i=rows.indexOf(document.activeElement);
  if(event.key==="Escape" || event.key==="Tab") {closeDocumentMenu(); if(event.key==="Escape") event.preventDefault(); return;}
  const index={ArrowDown:(i+1)%rows.length,ArrowUp:(i-1+rows.length)%rows.length,Home:0,End:rows.length-1}[event.key];
  if(index!==undefined){event.preventDefault();rows[index].focus();}
};
document.addEventListener("pointerdown",event=>{if(!event.target.closest("#document-menu"))closeDocumentMenu(false);});
window.addEventListener("resize",()=>closeDocumentMenu(false));
document.addEventListener("scroll",event=>{
  if (!menuAnchor || event.target.closest?.("#document-menu")) return;
  // A scroll event already queued when the menu opened must not dismiss it.
  const current=menuTrigger.getBoundingClientRect();
  if (current.left!==menuAnchor.left || current.top!==menuAnchor.top) closeDocumentMenu(false);
},true);
