"use strict";
let menuTrigger;
let listView = false;
try { listView = localStorage.getItem("glyph.libraryList") === "1"; } catch {}

function setListView() {
  document.getElementById("cards").classList.toggle("list",listView);
  const control = document.getElementById("list-view");
  control.textContent = listView ? "Сетка" : "Список";
  control.setAttribute("aria-label",listView ? "Показать сеткой" : "Показать списком");
  control.setAttribute("aria-pressed",String(listView));
}
setListView();
document.getElementById("list-view").onclick = () => {
  listView = !listView; setListView();
  try { localStorage.setItem("glyph.libraryList",listView ? "1" : "0"); } catch {}
};

function libraryTile(item,card) {
  const tile = document.createElement("article");
  tile.className = "doc-tile"; tile.dataset.id = item.id;
  const more = button("⋯",() => showDocumentMenu(item,more),"Действия с документом «" + item.title + "»");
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
}

async function readLibraryCopy(id) {
  if (!database || memory.has(id)) {
    const entry = memory.get(id);
    if (entry && !entry.meta.trashed) return entry;
  } else {
    const tx = database.transaction(["library","contents"]);
    const [meta,content] = await Promise.all([request(tx.objectStore("library").get(id)),request(tx.objectStore("contents").get(id))]);
    if (meta && !meta.trashed && content) return {meta,content};
  }
  throw new Error("Документ больше не доступен. Обновите библиотеку.");
}

async function changeLibraryItem(id,change) {
  if (!database || memory.has(id)) {
    const entry = memory.get(id);
    if (!entry) throw new Error("Документ уже удалён");
    const next = change({...entry.meta});
    if (next) {
      next.revision=(entry.meta.revision || 0)+1;
      if (writeRecovery(next,entry.content)) volatileDrafts.delete(id); else volatileDrafts.add(id);
      entry.meta=next;
    } else { removeRecovery(id); memory.delete(id); volatileDrafts.delete(id); }
  } else {
    await new Promise((resolve,reject) => {
      const tx = database.transaction(["library","contents"],"readwrite");
      const index = tx.objectStore("library");
      const lookup = index.get(id);
      let failure;
      lookup.onsuccess = () => {
        if (!lookup.result) { failure = new Error("Документ уже удалён"); tx.abort(); return; }
        try {
          const next = change({...lookup.result});
          if (next) { next.revision = (lookup.result.revision || 0) + 1; index.put(next); }
          else { index.delete(id); tx.objectStore("contents").delete(id); }
        } catch (error) { failure=error; tx.abort(); }
      };
      tx.oncomplete = resolve;
      tx.onabort = () => reject(failure || tx.error || new Error("Не удалось изменить документ"));
    });
  }
  await listDocuments(); renderCards();
}

function renameLibraryItem(item) {
  panel("Переименовать документ",body => {
    const input = textInput("Новое название",item.title); input.maxLength = 150;
    const apply = async () => {
      if (!input.value.trim()) {input.focus(); return;}
      await changeLibraryItem(item.id,meta => ({...meta,title:input.value.trim()}));
      $("dialog").close(); status("Название изменено");
    };
    input.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); safely(apply); } };
    body.append(input,button("Сохранить",apply)); input.focus(); input.select();
  });
}

async function duplicateLibraryItem(item) {
  const {meta,content}=await readLibraryCopy(item.id);
  const copy={...meta,id:DocModel.uuid(),title:meta.title+" (копия)",starred:false,revision:0,time:Date.now()};
  await storeDocument(copy,copy,content);
  await listDocuments(); renderCards(); status("Копия создана");
}

function removeLibraryItem(item) {
  const permanent = Boolean(item.trashed);
  panel(permanent ? "Удалить из этого браузера навсегда?" : "Переместить в корзину Glyph?",body => {
    const label = document.createElement("p"); label.textContent = item.title;
    const cancel=button("Отмена",() => $("dialog").close());
    body.append(label,cancel,button(permanent ? "Удалить навсегда" : "В корзину",async () => {
      await changeLibraryItem(item.id,meta => {
        if (permanent && !meta.trashed) throw new Error("Документ уже восстановлен");
        return permanent ? null : {...meta,trashed:Date.now()};
      });
      $("dialog").close(); status(permanent ? "Копия удалена из браузера" : "Документ в корзине Glyph");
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
  panel("Отправить документ",body => {
    const filename=document.createElement("p"); filename.textContent=file.name; body.append(filename);
    const payload={files:[file]};
    if (navigator.canShare?.(payload)) body.append(button("Выбрать получателя…",async () => {
      try { await navigator.share(payload); $("dialog").close(); }
      catch(error) { if(error.name!=="AbortError") status("Выберите «Скачать копию» для отправки файла",true); }
    }));
    body.append(button("Скачать копию",() => {download(file,file.name,file.type);$("dialog").close();status("Копия для отправки скачана");}));
  });
}

function showDocumentMenu(item,trigger,x,y) {
  closeDocumentMenu(false); menuTrigger=trigger; trigger.setAttribute("aria-expanded","true");
  const menu=$("document-menu"); menu.replaceChildren();
  const actions=item.trashed ? [
    ["Восстановить",() => changeLibraryItem(item.id,meta => {delete meta.trashed; return meta;})],
    ["Удалить навсегда…",() => removeLibraryItem(item)]
  ] : [
    ["Открыть",() => openRecent(item)],["Отправить…",() => shareLibraryItem(item)],
    ["Создать копию",() => duplicateLibraryItem(item)],["Переименовать…",() => renameLibraryItem(item)],
    [item.starred ? "Убрать из избранного" : "В избранное",() => changeLibraryItem(item.id,meta => ({...meta,starred:!meta.starred}))],
    ["В корзину…",() => removeLibraryItem(item)]
  ];
  for(const [name,run] of actions) {
    const row=button(name,() => {closeDocumentMenu(); return run();}); row.setAttribute("role","menuitem"); menu.append(row);
  }
  const box=trigger.getBoundingClientRect();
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
document.addEventListener("scroll",event=>{if(!event.target.closest?.("#document-menu"))closeDocumentMenu(false);},true);
