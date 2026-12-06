"use strict";
let layoutHistory = null;

async function documentCore(operation, payload) {
  const bytes = DocModel.utf8.encode(JSON.stringify(payload));
  return JSON.parse(new TextDecoder().decode(await glyphCodec(operation, bytes)));
}

async function editWordLayout() {
  if (!docTabs || active?.type !== "document") return;
  const owner = docTabs;
  const dialog = $("dialog");
  panel("Таблицы и колонтитулы", body => {
    const loading = document.createElement("p");
    loading.textContent = "Читаем разметку документа…";
    body.append(loading);
  });
  try {
    const layout = await documentCore(11, owner.snapshot());
    if (docTabs !== owner || !dialog.open) return;
    renderWordLayout(layout, owner);
  } catch (error) {
    if (docTabs === owner && dialog.open) $("dialog-body").textContent = String(error.message || error);
  }
}

function renderWordLayout(layout, owner) {
  const body = $("dialog-body");
  body.replaceChildren();
  const menu = document.createElement("div");
  const target = document.createElement("div");
  const editor = document.createElement("div");
  const message = document.createElement("p");
  const picker = document.createElement("select");
  menu.className = "layout-actions";
  target.className = "layout-preview";
  message.setAttribute("role","alert");
  const edit = (label, value, makeChange) => {
    editor.replaceChildren();
    message.textContent = "";
    const field = textInput(label,value);
    field.maxLength = 256;
    const submit = button("Применить", async () => {
      if (submit.disabled || docTabs !== owner) return;
      submit.disabled = true;
      try {
        const snapshot = owner.snapshot();
        const result = await documentCore(12,[snapshot,makeChange(field.value)]);
        if (docTabs !== owner || !$("dialog").open || $("dialog-body").lastChild !== message) return;
        const before = docTabs;
        replaceLayoutTabs(new DocumentTabs(result));
        layoutHistory = {before,after:docTabs,redo:false};
        $("dialog").close();
        status("Разметка изменена");
      } catch (error) {
        message.textContent = String(error.message || error);
      } finally {
        submit.disabled = false;
      }
    });
    const caption = document.createElement("label");
    caption.append(label,field);
    field.onkeydown = event => {
      if (event.key === "Enter") { event.preventDefault(); submit.click(); }
    };
    editor.append(caption,submit);
    field.focus();
    field.select();
  };
  const append = button("Добавить таблицу…", () => {
    edit("Строки × столбцы (до 12 × 8)","2 × 2",value => {
      const dimensions = value.match(/^\s*(\d+)\s*[×xX]\s*(\d+)\s*$/u);
      if (!dimensions) throw Error("Укажите размер таблицы, например 2 × 3.");
      return {kind:"table", rows:Number(dimensions[1]), columns:Number(dimensions[2])};
    });
  });
  menu.append(append);
  for (const [kind,label] of [["header","Верхний колонтитул"],["footer","Нижний колонтитул"]]) {
    const field = button(label, () => edit(label,layout[kind],text => ({kind,text})));
    field.disabled = layout[kind] === null;
    menu.append(field);
  }
  if (layout.tables.length) {
    picker.setAttribute("aria-label","Таблица");
    layout.tables.forEach((_,index) => picker.add(new Option("Таблица "+(index+1),index)));
    const draw = () => {
      const table = document.createElement("table"), rows = document.createElement("tbody");
      layout.tables[Number(picker.value)].forEach((row,i) => {
        const tr = document.createElement("tr");
        row.forEach((cell,j) => {
          const td = document.createElement("td");
          td.colSpan = cell.span;
          const label = "Ячейка "+(i+1)+":"+ (j+1);
          const control = button(cell.text || label, () => edit(label,cell.text,text =>
            ({kind:"cell",paragraph:cell.paragraph,text})),label);
          control.disabled = cell.paragraph === null;
          td.append(control); tr.append(td);
        });
        rows.append(tr);
      });
      table.append(rows);
      target.replaceChildren(table);
    };
    picker.onchange=draw;
    menu.append(picker);
    draw();
  }
  body.append(menu,target,editor,message);
}

function replaceLayoutTabs(book) {
  docTabs = book;
  closeFind(false);
  bookmark = null;
  painted = null;
  docTabs.mount();
  renderTabList();
  changed(false);
}

function layoutUndo(redo) {
  if (!layoutHistory || layoutHistory.redo !== redo) return false;
  if (redo && docTabs === layoutHistory.before) {
    replaceLayoutTabs(layoutHistory.after);
  } else if (!redo && docTabs === layoutHistory.after && docTabs.items.every(tab => !tab.undo.length)) {
    replaceLayoutTabs(layoutHistory.before);
  } else return false;
  layoutHistory.redo = !redo;
  sheet.focus({preventScroll:true});
  return true;
}
