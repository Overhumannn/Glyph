const DocModel = (() => {
  const utf8 = new TextEncoder();
  const decode = new TextDecoder();
  const tags = {body:"p", title:"h1", heading1:"h2", heading2:"h3", heading3:"h4"};
  const kinds = Object.fromEntries(Object.entries(tags).map(([kind, tag]) => [tag.toUpperCase(), kind]));
  const cssColor = value => "#" + value.toString(16).padStart(6, "0");
  const uuid = () => crypto.randomUUID();
  const safeLink = value => /^(https?:\/\/|mailto:)/i.test(value);
  const clamp = (n, min, max) => Math.min(Math.max(n, min), max);
  function color(value) {
    if (/^#[\da-f]{6}$/i.test(value)) return Number.parseInt(value.slice(1), 16);
    const channels = /^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/i.exec(value);
    if (channels) return Number(channels[1]) * 65536 + Number(channels[2]) * 256 + Number(channels[3]);
  }
  function addRun(node, text, style, links=true) {
    const part = document.createElement(links && style.link && safeLink(style.link) ? "a" : "span");
    if (part.tagName === "A") part.href = style.link;
    if (style.bold) part.style.fontWeight = "bold";
    if (style.italic) part.style.fontStyle = "italic";
    if (style.underline || style.strike) part.style.textDecoration = [style.underline && "underline", style.strike && "line-through"].filter(Boolean).join(" ");
    if (style.family) part.style.fontFamily = style.family;
    if (style.size) part.style.fontSize = style.size / 2 + "pt";
    if (style.color != null) {
      part.style.color = cssColor(style.color);
      if (style.highlight == null) {
        const light = ((style.color >> 16) * 299 + ((style.color >> 8) & 255) * 587 + (style.color & 255) * 114) / 1000;
        part.dataset.tone = light < 120 ? "dark" : light > 196 ? "light" : "normal";
        part.style.setProperty("--source-ink",part.style.color);
      }
    }
    if (style.highlight != null) part.style.backgroundColor = cssColor(style.highlight);
    part.textContent = text;
    node.append(part);
  }
  function pictureNode(picture) {
    const image = document.createElement("img");
    image.src = "data:image/" + picture.format + ";base64," + picture.data;
    image.alt = picture.alt;
    image.dataset.width = picture.width;
    image.dataset.height = picture.height;
    if (picture.display_width) image.style.width = picture.display_width + "pt";
    return image;
  }
  let paperFrame = 0;
  function paginate(sheet) {
    if (!sheet.dataset.paper) return;
    const paper = JSON.parse(sheet.dataset.paper);
    const top = paper.top / 15, height = paper.height / 15;
    const body = height - top - paper.bottom / 15, stride = height + 20;
    const positions = Array.from(sheet.children, node => ({
      node,
      y: node.offsetTop - (Number.parseFloat(node.style.getPropertyValue("--page-offset")) || 0) - top,
      height: node.offsetHeight
    }));
    let page = 0, shift = 0;
    for (const [i, line] of positions.entries()) {
      const y = line.y + shift;
      const explicit = i > 0 && line.node.dataset.pageBreak;
      if (explicit || (line.height <= body && y > page * stride + 1 && y + line.height > page * stride + body + 1)) {
        page = Math.max(page + 1, Math.ceil((y - body) / stride));
        shift = page * stride - line.y;
      }
      line.node.style.setProperty("--page-offset", shift + "px");
      page = Math.max(page, Math.floor((line.y + shift + line.height) / stride));
    }
    sheet.style.minHeight = (page * stride + height) + "px";
  }
  function schedulePages(sheet) {
    cancelAnimationFrame(paperFrame);
    if (sheet.dataset.paper) paperFrame = requestAnimationFrame(() => paginate(sheet));
  }
  function render(model, sheet, preview=false) {
    const paper = model.page;
    if (!preview && paper) {
      sheet.dataset.paper = JSON.stringify(paper);
      sheet.parentElement.style.width = paper.width / 15 + "px";
      sheet.style.padding = [paper.top,paper.right,paper.bottom,paper.left].map(v => v / 20 + "pt").join(" ");
      sheet.style.setProperty("--page-height",paper.height / 15 + "px");
    } else if (!preview) {
      delete sheet.dataset.paper;
      sheet.parentElement.style.removeProperty("width");
      for (const name of ["padding","min-height","--page-height"]) sheet.style.removeProperty(name);
    }
    const fragment = document.createDocumentFragment();
    for (const block of model.blocks) {
      const node = document.createElement(tags[block.kind] || "p");
      node.dataset.id = block.id;
      const fmt = block.format || {};
      if (fmt.alignment) node.style.textAlign = fmt.alignment;
      if (fmt.indent) node.style.marginLeft = fmt.indent + "pt";
      if (fmt.spacing) node.style.lineHeight = fmt.spacing / 100 * 1.35;
      if (fmt.line_height != null) node.style.lineHeight = fmt.line_height / 20 + "pt";
      if (fmt.space_before != null) node.style.marginTop = fmt.space_before / 20 + "pt";
      if (fmt.space_after != null) node.style.marginBottom = fmt.space_after / 20 + "pt";
      if (fmt.size) node.style.fontSize = fmt.size / 2 + "pt";
      if (fmt.list && fmt.list !== "none") node.dataset.list = fmt.list;
      if (fmt.page_break) node.dataset.pageBreak = "true";
      if (block.comments?.length) node.dataset.comments = JSON.stringify(block.comments);
      const bytes = utf8.encode(block.text);
      let start = 0;
      for (const run of block.runs) {
        addRun(node, decode.decode(bytes.subarray(start, run.end)), run.style, !preview);
        start = run.end;
      }
      if (block.picture) node.append(pictureNode(block.picture));
      if (!node.hasChildNodes()) node.append(document.createElement("br"));
      fragment.append(node);
    }
    sheet.replaceChildren(fragment);
    markers(sheet);
    if (!preview) paginate(sheet);
  }
  function markers(sheet) {
    let number = 0;
    for (const node of sheet.children) {
      const list = node.dataset.list;
      number = list === "numbered" ? number + 1 : 0;
      if (list) node.dataset.marker = {numbered:number + ".", bullet:"•", checklist:"☐", checked:"☑"}[list] || "";
      else delete node.dataset.marker;
    }
  }
  function runStyle(node, parent) {
    const style = {...parent};
    const css = node.style;
    const tag = node.tagName;
    if (tag === "B" || tag === "STRONG" || css.fontWeight === "bold" || Number(css.fontWeight) >= 600) style.bold = true;
    if (css.fontWeight === "normal" || css.fontWeight === "400") delete style.bold;
    if (tag === "I" || tag === "EM" || css.fontStyle === "italic") style.italic = true;
    if (css.fontStyle === "normal") delete style.italic;
    if (tag === "U" || css.textDecoration.includes("underline")) style.underline = true;
    if (["S","STRIKE","DEL"].includes(tag) || css.textDecoration.includes("line-through")) style.strike = true;
    if (css.textDecoration === "none") { delete style.underline; delete style.strike; }
    const family = css.fontFamily || node.getAttribute("face");
    if (family) style.family = family.replace(/^["']|["']$/g,"");
    if (css.fontSize) {
      const points = parseFloat(css.fontSize) * (css.fontSize.endsWith("px") ? 0.75 : 1);
      if (Number.isFinite(points)) style.size = clamp(Math.round(points * 2), 12, 192);
    }
    const ink = color(css.color || node.getAttribute("color") || "");
    if (ink != null) style.color = ink;
    const highlight = color(css.backgroundColor);
    if (highlight != null) style.highlight = highlight;
    if (tag === "A" && safeLink(node.getAttribute("href") || "")) style.link = node.getAttribute("href");
    return style;
  }
  function pictureData(node) {
    const match = /^data:image\/(png|jpeg);base64,([A-Za-z0-9+/=]+)$/i.exec(node.getAttribute("src") || "");
    if (!match) return;
    const picture = {format:match[1], data:match[2], width:Number(node.dataset.width) || node.naturalWidth,
      height:Number(node.dataset.height) || node.naturalHeight, alt:node.alt.slice(0,250)};
    if (node.style.width.endsWith("pt")) picture.display_width = clamp(Math.round(parseFloat(node.style.width)),12,540);
    return picture;
  }
  function read(sheet) {
    const blocks = [];
    const seen = new Set();
    function readBlock(element, nodes, tag) {
      if (seen.has(element.dataset.id)) {
        delete element.dataset.comments;
        delete element.dataset.pageBreak;
        delete element.dataset.id;
      }
      if (!element.dataset.id) {
        element.dataset.id = uuid();
      }
      seen.add(element.dataset.id);
      const format = {};
      const css = element.style;
      const align = css.textAlign || element.getAttribute("align");
      if (["left","right","center","justify"].includes(align)) format.alignment = align;
      if (css.marginLeft.endsWith("pt")) format.indent = clamp(Math.round(parseFloat(css.marginLeft)),0,300);
      if (css.fontSize.endsWith("pt")) format.size = clamp(Math.round(parseFloat(css.fontSize) * 2),12,192);
      if (css.lineHeight && Number.isFinite(Number(css.lineHeight))) format.spacing = clamp(Math.round(Number(css.lineHeight) / 1.35 * 100),60,400);
      if (css.lineHeight.endsWith("pt")) format.line_height = clamp(Math.round(parseFloat(css.lineHeight)*20),20,14400);
      if (css.marginTop.endsWith("pt")) format.space_before = clamp(Math.round(parseFloat(css.marginTop)*20),0,14400);
      if (css.marginBottom.endsWith("pt")) format.space_after = clamp(Math.round(parseFloat(css.marginBottom)*20),0,14400);
      if (element.dataset.list) format.list = element.dataset.list;
      if (element.dataset.pageBreak) format.page_break = true;
      let block, bytes, styleKey;
      function paragraph(id) {
        block = {id, kind:kinds[tag] || "body", text:"", runs:[], format:{...format}};
        blocks.push(block);
        bytes = 0;
        styleKey = null;
      }
      paragraph(element.dataset.id);
      if (element.dataset.comments) block.comments = JSON.parse(element.dataset.comments);
      function append(text, style) {
        const lines = text.replace(/\r\n?/g,"\n").split("\n");
        for (let i = 0; i < lines.length; i++) {
          if (i) paragraph(uuid());
          if (!lines[i]) continue;
          block.text += lines[i];
          bytes += utf8.encode(lines[i]).length;
          const key = JSON.stringify(style, Object.keys(style).sort());
          if (key !== styleKey) block.runs.push({end:bytes, style});
          else block.runs[block.runs.length - 1].end = bytes;
          styleKey = key;
        }
      }
      function visit(node, inherited, last) {
        if (node.nodeType === Node.TEXT_NODE) { append(node.data, inherited); return; }
        if (node.nodeType !== Node.ELEMENT_NODE) return;
        if (node.tagName === "BR") { if (!last) paragraph(uuid()); return; }
        if (node.tagName === "IMG") {
          const picture = pictureData(node);
          if (picture) { if (block.picture) paragraph(uuid()); block.picture = picture; }
          return;
        }
        const style = runStyle(node, inherited);
        Array.from(node.childNodes).forEach((child,i,list) => visit(child,style,last && i === list.length - 1));
      }
      nodes.forEach((node,i) => visit(node,{},i === nodes.length - 1));
    }
    let stray = [];
    function flush() { if (stray.length) { readBlock(document.createElement("p"),stray,"P"); stray = []; } }
    for (const node of sheet.childNodes) {
      if (node.nodeType === Node.ELEMENT_NODE && /^(P|DIV|H[1-6])$/.test(node.tagName)) {
        flush();
        readBlock(node,Array.from(node.childNodes),node.tagName);
      } else stray.push(node);
    }
    flush();
    if (!blocks.length) readBlock(document.createElement("p"),[],"P");
    return sheet.dataset.paper ? {blocks,page:JSON.parse(sheet.dataset.paper)} : {blocks};
  }
  return {read, render, markers, schedulePages, pictureNode, uuid, safeLink, utf8, decode};
})();
