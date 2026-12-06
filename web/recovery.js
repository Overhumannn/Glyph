"use strict";

// Independent storage for browsers with unavailable or quota-limited IndexedDB.
// Each setItem atomically replaces one complete draft. Recovery keys never contain document titles.
const draftPrefix = "glyph.recovery.v1.";
function readRecoveryEntries() {
  const result = new Map();
  try {
    for (let i=0; i<localStorage.length; i++) {
      const key=localStorage.key(i);
      if (!key?.startsWith(draftPrefix)) continue;
      try {
        const item=JSON.parse(localStorage.getItem(key));
        if (!item || key!==draftPrefix+item.meta.id || typeof item.meta.title!=="string" || item.meta.type!=="document" || !item.content?.blocks?.length) continue;
        result.set(item.meta.id,item);
      } catch { /* Keep an unreadable record on disk for recovery. */ }
    }
  } catch { /* Some browser policies deny both stores. */ }
  return result;
}
function writeRecovery(meta, content) {
  if (meta.type!=="document") return false;
  try { localStorage.setItem(draftPrefix+meta.id,JSON.stringify({meta,content})); return true; }
  catch { return false; }
}
function removeRecovery(id) {
  try { localStorage.removeItem(draftPrefix+id); } catch { /* An active document still has its primary copy. */ }
}
function rescueBeforeExit() {
  if (!active || active.type!=="document" || active.version===active.saved) return false;
  const {id, title, source, type, starred, hidden, importWarning}=active;
  const rescueId=active.rescueId || (active.rescueId=DocModel.uuid());
  const item={id:rescueId,title,source,type,starred,hidden,importWarning,revision:0,time:Date.now(),emergency:true,originalId:id};
  active.rescueOnExit = writeRecovery(item,docTabs.snapshot());
  return active.rescueOnExit;
}
