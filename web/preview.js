"use strict";

const standardPaper = {width:11906,height:16838,top:1440,right:1440,bottom:1440,left:1440};
const queuedPreviews = new Map();
const previewQueue = [];
let drawingPreview = false;

async function libraryContent(id) {
  const local = memory.get(id)?.content;
  if (local || !database) return local;
  return request(database.transaction("contents").objectStore("contents").get(id));
}

function clearPreviewObservers() {
  previewObserver.disconnect();
  previewSizes.disconnect();
  queuedPreviews.clear();
  previewQueue.length = 0;
}

const previewObserver = new IntersectionObserver(entries => {
  for (const entry of entries) if (entry.isIntersecting) {
    const node = entry.target;
    const item = queuedPreviews.get(node);
    if (item) previewQueue.push({node,item});
    queuedPreviews.delete(node);
    previewObserver.unobserve(node);
  }
  void drawPreviews();
}, {rootMargin:"120px"});
const previewSizes = new ResizeObserver(entries => {
  for (const entry of entries) fitPreview(entry.target);
});

function createPreview(item,source) {
  const cover = document.createElement("div");
  cover.className = "cover";
  cover.setAttribute("aria-hidden","true");
  const paper = document.createElement("div");
  paper.className = "thumb";
  if (item.type !== "pdf" && item.preview?.trim()) {
    const excerpt = document.createElement("div");
    excerpt.className = "thumb-excerpt";
    excerpt.textContent = item.preview;
    paper.append(excerpt);
  } else {
    const mark = document.createElement("span");
    mark.className = "thumb-file";
    mark.textContent = source.toUpperCase();
    paper.append(mark);
  }
  cover.append(paper);
  if (!$("cards").classList.contains("list")) {
    queuedPreviews.set(paper,item);
    previewObserver.observe(paper);
  }
  return cover;
}

function fitPreview(node) {
  const content = node.firstElementChild;
  const width = Number(node.dataset.pageWidth);
  if (content && width && node.clientWidth) {
    content.style.transform = "scale(" + node.clientWidth / width + ")";
  }
}

function showDocumentPreview(node, model) {
  const paper = model.page || standardPaper;
  const width = paper.width / 15;
  const sheet = document.createElement("div");
  sheet.className = "document-sheet thumb-sheet";
  sheet.style.width = width + "px";
  sheet.style.height = paper.height / 15 + "px";
  sheet.style.padding = [paper.top,paper.right,paper.bottom,paper.left].map(twips => twips/15+"px").join(" ");
  const blocks = [];
  let hasContent = false;
  const nextTab = model.tabs?.[1]?.start;
  for (const block of model.blocks) {
    if (block.id === nextTab) break;
    if (block.format?.page_break) {
      if (hasContent) break;
      blocks.length = 0;
    }
    blocks.push(block);
    if (block.text.trim() || block.picture) hasContent = true;
    if (blocks.length >= 48) break;
  }
  DocModel.render({blocks},sheet,true);
  node.style.aspectRatio = width + " / " + paper.height/15;
  node.dataset.pageWidth = width;
  node.replaceChildren(sheet);
  fitPreview(node);
  previewSizes.observe(node);
}

async function drawPreviews() {
  if (drawingPreview) return;
  drawingPreview = true;
  try {
    while (previewQueue.length) {
      const {node,item} = previewQueue.shift();
      if (!node.isConnected || $("library").hidden) continue;
      try {
        const model = await libraryContent(item.id);
        if (!model || !node.isConnected || $("library").hidden) continue;
        if (item.type === "pdf") {
          const bytes = model instanceof Uint8Array ? model.slice() : new Uint8Array(model.slice(0));
          const png = await glyphCodec(15,bytes);
          if (!node.isConnected || $("library").hidden) continue;
          const image = document.createElement("img");
          image.className = "thumb-image";
          image.alt = "";
          const url = URL.createObjectURL(new Blob([png],{type:"image/png"}));
          image.onload = () => {
            node.style.aspectRatio = image.naturalWidth + " / " + image.naturalHeight;
            node.replaceChildren(image);
            URL.revokeObjectURL(url);
          };
          image.onerror = () => URL.revokeObjectURL(url);
          image.src = url;
        } else if (model.blocks) {
          showDocumentPreview(node,model);
        }
      } catch {
        // A preview failure leaves the document available through the normal opening flow.
      }
    }
  } finally {
    drawingPreview = false;
  }
}
