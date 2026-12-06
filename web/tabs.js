"use strict";

function newTabState(id, name, model, depth=0) {
  return {id, name, model, depth, node:null, dirty:false, caret:null, scroll:0, undo:[], redo:[], group:null, outlineClosed:false, folded:new Set()};
}
function newSheet() {
  const node = document.createElement("article");
  node.className = "document-sheet";
  node.contentEditable = "true";
  node.spellcheck = true;
  node.lang = "ru";
  node.setAttribute("role","textbox");
  node.setAttribute("aria-label","Текст документа");
  node.setAttribute("aria-multiline","true");
  return node;
}

class DocumentTabs {
  constructor(documentModel) {
    const {blocks,page,tabs,active_tab} = documentModel;
    this.page = page;
    this.wordSource = documentModel.word_source;
    this.explicit = Boolean(tabs?.length);
    if (this.explicit) {
      const byId = new Map(blocks.map((block,i) => [block.id,i]));
      this.items = tabs.map((tab,i) => newTabState(tab.id,tab.name,{
        blocks:blocks.slice(byId.get(tab.start),i+1 < tabs.length ? byId.get(tabs[i+1].start) : blocks.length), page
      },tab.depth || 0));
    } else {
      this.items = [newTabState(DocModel.uuid(),"Вкладка 1",documentModel)];
    }
    this.index = Math.max(0,this.items.findIndex(tab => tab.id === active_tab));
    this.searchCache = null;
  }
  get current() { return this.items[this.index]; }
  model(tab) {
    if (tab.dirty) { tab.model = DocModel.read(tab.node); tab.dirty = false; }
    return tab.model;
  }
  snapshot() {
    if (!this.explicit) return {...this.model(this.current),word_source:this.wordSource};
    const blocks = [], tabs = [];
    for (const tab of this.items) {
      const part = this.model(tab);
      tabs.push({id:tab.id,name:tab.name,start:part.blocks[0].id,...(tab.depth ? {depth:tab.depth} : {})});
      for (const block of part.blocks) blocks.push(block);
    }
    return {blocks,page:this.page,tabs,active_tab:this.current.id,word_source:this.wordSource};
  }
  mount() {
    const tab = this.current;
    const fresh = !tab.node;
    if (fresh) tab.node = newSheet();
    sheet.removeAttribute("id");
    sheet.replaceWith(tab.node);
    sheet = tab.node;
    sheet.id = "sheet";
    if (fresh) DocModel.render(tab.model,sheet);
    else DocModel.schedulePages(sheet);
  }
}

let docTabs = null;
let currentHit = null;
let outlineFrame = 0;

function openTabs(model) {
  layoutHistory = null;
  docTabs = new DocumentTabs(model);
  $("tab-filter").value = "";
  closeFind(false);
  docTabs.mount();
  renderTabList();
}
function switchTab(index, remember=true) {
  if (!docTabs.items[index]) return;
  let depth = docTabs.items[index].depth;
  for (let i = index-1; i >= 0 && depth; i--) {
    const ancestor = docTabs.items[i];
    if (ancestor.depth < depth) { ancestor.outlineClosed = false; depth = ancestor.depth; }
  }
  if (index === docTabs.index) { renderTabList(); restore(); return; }
  const old = docTabs.current;
  old.caret = saveCaret();
  old.scroll = $("desk").scrollTop;
  old.group = null;
  docTabs.index = index;
  bookmark = null;
  painted = null;
  currentHit = null;
  globalThis.CSS?.highlights?.delete("glyph-match");
  docTabs.mount();
  $("desk").scrollTop = docTabs.current.scroll;
  if (remember && docTabs.explicit) changed(false);
  sheet.focus({preventScroll:true});
  const caret = docTabs.current.caret;
  if (caret && sheet.contains(caret.start) && sheet.contains(caret.end)) {
    const range = document.createRange();
    range.setStart(caret.start,caret.from); range.setEnd(caret.end,caret.to); selectRange(range);
  } else if (!bookmark || !sheet.contains(bookmark.commonAncestorContainer)) {
    const range = document.createRange(); range.selectNodeContents(sheet); range.collapse(true); selectRange(range);
  }
  renderTabList(); updateCount(); syncToolbar();
  if (!$("find-bar").hidden) renderFind();
}
function saveCaret() {
  const selection = getSelection();
  const range = selection.rangeCount && sheet.contains(selection.anchorNode) && sheet.contains(selection.focusNode)
    ? selection.getRangeAt(0) : bookmark;
  if (!range || !sheet.contains(range.commonAncestorContainer)) return null;
  return {start:range.startContainer,from:range.startOffset,end:range.endContainer,to:range.endOffset};
}
function addTab(child=false) {
  if (!docTabs || (child && docTabs.current.depth >= 255)) return;
  let n = docTabs.items.length+1;
  while (docTabs.items.some(tab => tab.name === "Вкладка " + n)) n++;
  const model = emptyDocument(); model.page = docTabs.page;
  const depth = child ? docTabs.current.depth + 1 : 0;
  let index = docTabs.items.length;
  if (child) {
    index = docTabs.index + 1;
    while (index < docTabs.items.length && docTabs.items[index].depth >= depth) index++;
  }
  docTabs.items.splice(index,0,newTabState(DocModel.uuid(),"Вкладка " + n,model,depth));
  docTabs.explicit = true;
  docTabs.searchCache = null;
  $("tab-filter").value = "";
  switchTab(index);
}
function renameTab() {
  const tab = docTabs.current;
  panel("Переименовать вкладку",body => {
    const input = textInput("Название вкладки",tab.name);
    function commit() {
      const name = input.value.trim();
      if (!name || Array.from(name).length > 120 || /[\u0000-\u001f\u007f-\u009f]/u.test(name)) {
        input.setCustomValidity("Введите название длиной от 1 до 120 символов"); input.reportValidity(); return;
      }
      tab.name = name; docTabs.explicit = true;
      $("tab-filter").value = ""; $("dialog").close(); renderTabList(); changed(false);
      if (!$("find-bar").hidden) renderFind();
    }
    input.oninput = () => input.setCustomValidity("");
    input.onkeydown = event => { if (event.key === "Enter") { event.preventDefault(); commit(); } };
    body.append(input,button("Сохранить название",commit)); input.focus(); input.select();
  });
}
function foldButton(key, label, closed, toggle) {
  const name = (closed ? "Развернуть " : "Свернуть ") + label;
  const control = button(closed ? "▸" : "▾",() => {
    toggle();
    renderTabList();
    $("tab-list").querySelector('[data-fold-key="'+CSS.escape(key)+'"]')?.focus({preventScroll:true});
  },name);
  control.className = "fold-toggle";
  control.dataset.foldKey = key;
  control.setAttribute("aria-expanded",String(!closed));
  return control;
}
function renderTabList() {
  if (!docTabs) return;
  const query = $("tab-filter").value.trim().toLocaleLowerCase(), rows = document.createDocumentFragment();
  let closedDepth = Infinity;
  for (const [index,tab] of docTabs.items.entries()) {
    if (!query && tab.depth > closedDepth) continue;
    const hasChildren = docTabs.items[index+1]?.depth > tab.depth;
    closedDepth = hasChildren && tab.outlineClosed ? tab.depth : Infinity;
    if (!tab.name.toLocaleLowerCase().includes(query)) continue;
    const current = index === docTabs.index;
    const row = document.createElement("div");
    row.className = "tab-row" + (current ? " current" : "");
    row.style.setProperty("--tab-depth",Math.min(tab.depth,5));
    const link = button(tab.name,() => switchTab(index));
    link.className = "tab-link"; link.title = tab.name; link.setAttribute("aria-current",String(current));
    row.append(link); rows.append(row);
    const headings = current ? Array.from(sheet.querySelectorAll(":scope > :is(h1,h2,h3,h4)")).filter(h => h.textContent.trim()) : [];
    if (hasChildren || headings.length) {
      row.prepend(foldButton(tab.id,tab.name,tab.outlineClosed,() => { tab.outlineClosed = !tab.outlineClosed; }));
    }
    if (current) {
      if (tab.depth < 255) {
        const child = button("+",() => addTab(true),"Добавить подвкладку");
        child.className = "tab-rename"; row.append(child);
      }
      const rename = button("✎",renameTab,"Переименовать вкладку"); rename.className="tab-rename"; row.append(rename);
      if (tab.outlineClosed) continue;
      let hiddenBelow = Infinity;
      for (const [i,heading] of headings.entries()) {
        const level = Number(heading.tagName[1]);
        if (level > hiddenBelow) continue;
        const label = heading.textContent.trim();
        const id = heading.dataset.id ||= DocModel.uuid();
        const branch = Number(headings[i+1]?.tagName[1]) > level;
        const closed = branch && tab.folded.has(id);
        hiddenBelow = closed ? level : Infinity;
        const line = document.createElement("div");
        line.className = "heading-row"; line.style.setProperty("--depth",Math.min(tab.depth,5) + Math.max(0,level-2));
        if (branch) line.append(foldButton(id,label,closed,() => {
          if (closed) tab.folded.delete(id); else tab.folded.add(id);
        }));
        const jump = button(label,() => {
          sheet.focus({preventScroll:true});
          const range = document.createRange(); range.selectNodeContents(heading); range.collapse(true); selectRange(range);
          heading.scrollIntoView({block:"nearest"});
        });
        jump.className = "tab-heading"; line.append(jump); rows.append(line);
      }
    }
  }
  if (!rows.childNodes.length) { const empty = document.createElement("p"); empty.className = "empty"; empty.textContent = "Вкладок не найдено"; rows.append(empty); }
  $("tab-list").replaceChildren(rows);
}
function tabsEdited() {
  docTabs.current.dirty = true; docTabs.searchCache = null; currentHit = null;
  globalThis.CSS?.highlights?.delete("glyph-match");
  cancelAnimationFrame(outlineFrame);
  outlineFrame = requestAnimationFrame(() => {
    if (active?.type !== "document") return;
    renderTabList();
    if (!$("find-bar").hidden) renderFind();
  });
}

// The browser has one native undo stack per page. Each writing tab keeps its own edit groups.
function historyPoint() {
  const path = node => {
    const indices = [];
    while (node && node !== sheet) {
      indices.unshift(Array.prototype.indexOf.call(node.parentNode.childNodes,node)); node = node.parentNode;
    }
    return indices;
  };
  const caret = saveCaret();
  return {html:sheet.innerHTML, caret:caret && [path(caret.start),caret.from,path(caret.end),caret.to]};
}
function pushHistory(stack, state) {
  stack.push(state);
  let size = 0;
  for (let i=stack.length-1; i>=0; i--) {
    size += stack[i].html.length*2;
    if (stack.length-i > 80 || (size > 12*1024*1024 && i < stack.length-1)) {
      stack.splice(0,i+1); break;
    }
  }
}
function rememberEdit(kind="command") {
  if (!docTabs) return;
  if (layoutHistory?.redo) layoutHistory = null;
  const tab = docTabs.current;
  const now = performance.now();
  const grouped = kind === "insertText" || kind.startsWith("deleteContent") || kind === "insertCompositionText";
  const caret = saveCaret();
  if (!grouped || tab.group?.kind !== kind || now-tab.group.time > 700 ||
      !caret || tab.group.end !== caret.start || tab.group.offset !== caret.from || caret.from !== caret.to) {
    pushHistory(tab.undo,historyPoint());
  }
  tab.redo.length = 0;
  tab.group = grouped ? {kind,time:now} : null;
}
function historyChanged() {
  const group = docTabs?.current.group, caret = group && saveCaret();
  if (caret) { group.end = caret.end; group.offset = caret.to; }
}
function undoTab(redo) {
  if (layoutUndo(redo)) return;
  const tab = docTabs.current, source = redo ? tab.redo : tab.undo, target = redo ? tab.undo : tab.redo;
  if (!source.length) return;
  pushHistory(target,historyPoint());
  const state = source.pop(); tab.group = null; bookmark = null;
  sheet.innerHTML = state.html;
  const at = path => path.reduce((node,i) => node.childNodes[i],sheet);
  const range = document.createRange();
  if (state.caret) {
    const [a,i,b,j] = state.caret; range.setStart(at(a),i); range.setEnd(at(b),j);
  } else { range.selectNodeContents(sheet); range.collapse(true); }
  sheet.focus({preventScroll:true}); selectRange(range); DocModel.markers(sheet); changed(); syncToolbar();
}

function inlineNodes(block) {
  if (block.nodeType === Node.TEXT_NODE) return [block];
  const walker = document.createTreeWalker(block,NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT,{
    acceptNode:node => node.nodeType === Node.TEXT_NODE || node.nodeName === "BR" ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP
  });
  const nodes = [];
  while (walker.nextNode()) nodes.push(walker.currentNode);
  return nodes;
}
function paragraphText(node) {
  if (!node.querySelector?.("br")) return node.textContent;
  return inlineNodes(node).map(part => part.nodeName === "BR" ? "\n" : part.data).join("");
}
function documentMatches() {
  const book = docTabs;
  const query = $("find-query").value;
  if (!book) return Promise.resolve([]);
  const only = $("find-scope").value === "current" ? book.index : -1;
  const cache = book.searchCache;
  if (cache && cache.query === query && cache.only === only) return cache.result;
  const tabs = [];
  for (const [index,tab] of (query ? book.items : []).entries()) {
    if (only >= 0 && index !== only) continue;
    const paragraphs = tab.node ? Array.from(tab.node.childNodes,paragraphText) : tab.model.blocks.map(b => b.text);
    tabs.push([index,paragraphs]);
  }
  const result = (query ? documentCore(13,[query,tabs]) : Promise.resolve([])).then(hits => {
    const paragraphs = new Map(tabs);
    return hits.map(([tab,block,from,to]) => ({tab,block,from,to,snippet:paragraphs.get(tab)[block].slice(Math.max(0,from-16),from+52)}));
  });
  book.searchCache = {query,only,result};
  return result;
}
function rangeFor(hit) {
  const paragraph = sheet.childNodes[hit.block];
  if (!paragraph) return null;
  let offset = 0, started = false;
  const range = document.createRange();
  for (const node of inlineNodes(paragraph)) {
    if (node.nodeName === "BR") { offset++; continue; }
    const end = offset + node.length;
    if (!started && end > hit.from) { range.setStart(node,hit.from-offset); started = true; }
    if (started && end >= hit.to) { range.setEnd(node,hit.to-offset); return range; }
    offset = end;
  }
  return null;
}
function showHit(hit) {
  if (!hit) return;
  if (docTabs.index !== hit.tab) {
    if (!docTabs.items[hit.tab].name.toLocaleLowerCase().includes($("tab-filter").value.trim().toLocaleLowerCase())) $("tab-filter").value = "";
    switchTab(hit.tab);
  }
  const range = rangeFor(hit);
  if (!range) return;
  currentHit = hit; selectRange(range);
  if (globalThis.CSS?.highlights) CSS.highlights.set("glyph-match",new Highlight(range));
  (range.startContainer.parentElement || sheet).scrollIntoView({block:"nearest"});
  $("find-query").focus({preventScroll:true});
  renderFind();
}
function renderFind() { return safely(updateFind); }
async function updateFind() {
  const pending = documentMatches();
  const hits = await pending;
  if ($("find-bar").hidden || docTabs?.searchCache?.result !== pending) return;
  const selected = hits.indexOf(currentHit);
  $("find-count").textContent = !$("find-query").value ? "" : !hits.length ? "Совпадений нет" :
    selected >= 0 ? (selected+1)+" из "+hits.length+" · "+docTabs.items[currentHit.tab].name : "Совпадений: "+hits.length;
  $("find-prev").disabled = $("find-next").disabled = $("replace-all").disabled = !hits.length;
  $("find-results").replaceChildren(...hits.slice(0,5).map(hit => {
    const result = button(docTabs.items[hit.tab].name+" · "+hit.snippet,() => showHit(hit));
    result.className = "find-hit"; return result;
  }));
}
function stepHit(direction) { return safely(() => goToMatch(direction)); }
async function goToMatch(direction) {
  const pending = documentMatches();
  const hits = await pending;
  if ($("find-bar").hidden || docTabs?.searchCache?.result !== pending) return;
  if (!hits.length) return;
  const i = hits.indexOf(currentHit);
  showHit(hits[i < 0 ? (direction > 0 ? 0 : hits.length-1) : (i+direction+hits.length)%hits.length]);
}
function findText() {
  if (!docTabs) return;
  if ($("find-bar").hidden) {
    $("find-query").value = bookmark?.toString() || "";
    currentHit = null; $("find-bar").hidden = false;
  }
  $("find-query").focus(); $("find-query").select(); renderFind();
}
function closeFind(focus=true) {
  $("find-bar").hidden = true; currentHit = null;
  globalThis.CSS?.highlights?.delete("glyph-match");
  if (focus) restore();
}
async function replaceDocumentMatches() {
  const book = docTabs, pending = documentMatches(), owner = active, version = owner?.version;
  const hits = await pending;
  if (docTabs !== book || owner !== active || version !== owner?.version || !hits.length) return;
  const query = $("find-query").value, original = book.index, replacement = $("replacement").value;
  const indices = [...new Set(hits.map(hit => hit.tab))];
  const results = await Promise.all(indices.map(index => documentCore(14,[book.model(book.items[index]),query,replacement])));
  if (docTabs !== book || owner !== active || version !== owner.version || book.searchCache?.result !== pending) return;
  for (const [i,index] of indices.entries()) {
    switchTab(index,false);
    rememberEdit();
    DocModel.render(results[i],sheet);
    bookmark = null;
    changed();
  }
  switchTab(original,false); currentHit = null; renderFind();
  status("Заменено: "+hits.length); $("find-query").focus();
}

function continuousModel(model) {
  if (!model.tabs?.length) return model;
  const starts = new Map(model.tabs.map((tab,i) => [tab.start,{tab,i}]));
  const blocks = [];
  for (const block of model.blocks) {
    const start = starts.get(block.id);
    if (start) {
      const name = start.tab.name;
      blocks.push({id:DocModel.uuid(),kind:"heading1",text:name,runs:[{end:DocModel.utf8.encode(name).length,style:{}}],
        format:{page_break:start.i > 0}});
    }
    blocks.push(start && block.format?.page_break ? {...block,format:{...block.format,page_break:false}} : block);
  }
  return {blocks,page:model.page};
}
window.addEventListener("beforeprint",() => {
  if (active?.type !== "document") return;
  $("print-document")?.remove();
  const host = document.createElement("div"), paper = newSheet();
  host.id = "print-document"; paper.contentEditable = "false";
  host.append(paper); document.body.append(host);
  DocModel.render(continuousModel(docTabs.snapshot()),paper);
});
window.addEventListener("afterprint",() => $("print-document")?.remove());
