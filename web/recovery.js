"use strict";

const draftPrefix = "glyph.recovery.v2.";
const legacyDraftPrefix = "glyph.recovery.v1.";
const recoveryMetadataPrefix = "glyph.recovery.metadata.v2.";
const memoryWarning = "Browser storage is unavailable. Download a copy to keep this draft.";
const metadataFields = ["title","starred","hidden","trashed","time"];

function recoveryMetadata(id) {
  const prefix = recoveryMetadataPrefix+id+".";
  const result = {};
  for (const field of metadataFields) {
    const value = localStorage.getItem(prefix+field);
    if (value!==null) result[field]=JSON.parse(value);
  }
  return result;
}

function recoveryItem(key) {
  try {
    const item = JSON.parse(localStorage.getItem(key));
    if (typeof item?.meta?.id!=="string" || typeof item.meta.title!=="string" ||
        item.meta.type!=="document" || !item.content?.blocks?.length) return;
    const legacy = key===legacyDraftPrefix+item.meta.id;
    if (!legacy && !key.startsWith(draftPrefix+item.meta.id+".")) return;
    return {...item,key,legacy};
  } catch { /* Keep unreadable or unavailable drafts on disk. */ }
}

function readRecoveryEntries() {
  const groups = new Map();
  const superseded = new Set();
  const seen = new Set();
  const result = new Map();
  try {
    for (let i=0; i<localStorage.length; i++) {
      const key=localStorage.key(i);
      if (!key?.startsWith(draftPrefix) && !key?.startsWith(legacyDraftPrefix)) continue;
      if (seen.has(key)) continue;
      seen.add(key);
      const item = recoveryItem(key);
      if (!item) continue;
      const id=item.meta.id;
      if (!groups.has(id)) groups.set(id,[]);
      groups.get(id).push(item);
      if (typeof item.parent==="string" && item.parent.startsWith(draftPrefix)) superseded.add(item.parent);
    }
    for (const [id,items] of groups) {
      const hasNew = items.some(item => !item.legacy);
      const deleted = localStorage.getItem(recoveryMetadataPrefix+id+".deleted");
      const revisions = items.filter(item => !superseded.has(item.key) && item.key!==deleted &&
        (!item.legacy || (!hasNew && deleted===null)) &&
        !localStorage.getItem(recoveryMetadataPrefix+item.key.slice(item.key.lastIndexOf(".")+1)+".deleted"));
      revisions.sort((a,b) => (b.meta.revision || 0)-(a.meta.revision || 0) ||
        (b.meta.time || 0)-(a.meta.time || 0) || a.key.localeCompare(b.key));
      revisions.forEach(({meta,content,key},index) => {
        const copy = index>0 || deleted!==null;
        const entryId = copy ? key.slice(key.lastIndexOf(".")+1) : id;
        if (localStorage.getItem(recoveryMetadataPrefix+entryId+".deleted")) return;
        const base = copy ? {...meta,id:entryId,title:meta.title+" (recovery copy)",hidden:false,trashed:null} : meta;
        const overlay = recoveryMetadata(entryId);
        result.set(entryId,{meta:{...base,...overlay,time:Math.max(base.time || 0,overlay.time || 0)},content,key});
      });
    }
  } catch { /* Some browser policies deny both stores. */ }
  return result;
}

const readRecoveryEntry = id => readRecoveryEntries().get(id);

async function withRecoveryLock(action, unavailable) {
  let entered = false;
  try {
    if (navigator.locks) return await navigator.locks.request("glyph.recovery",() => {
      entered = true;
      return action();
    });
  } catch (error) {
    if (entered) throw error;
  }
  if (unavailable) return unavailable();
  throw new Error("Shared recovery storage cannot be updated safely in this browser.");
}

// A renderer can observe stale localStorage even after acquiring a Web Lock.
// Commit under a unique key and retire only the immutable revision this edit replaces.
function writeRecovery(meta,content,parent) {
  if (meta.type!=="document") return null;
  const key = draftPrefix+meta.id+"."+DocModel.uuid();
  try { localStorage.setItem(key,JSON.stringify({meta,content,parent})); }
  catch { return null; }
  if (parent?.startsWith(draftPrefix)) {
    try { localStorage.removeItem(parent); } catch { /* The child still supersedes its parent. */ }
  }
  return key;
}

function changeRecoveryMetadata(id,change) {
  return withRecoveryLock(() => {
    const entry = readRecoveryEntry(id);
    if (!entry) throw new Error("The document is unavailable or was deleted.");
    const next = change({...entry.meta});
    const prefix = recoveryMetadataPrefix+id+".";
    try {
      if (!next) {
        // Retire the original ID and this exact revision. A racing new revision can still be recovered.
        localStorage.setItem(prefix+"deleted",entry.key);
        localStorage.removeItem(entry.key);
        localStorage.removeItem(legacyDraftPrefix+id);
      } else {
        for (const field of metadataFields) {
          if (next[field]!==entry.meta[field]) localStorage.setItem(prefix+field,JSON.stringify(next[field] ?? null));
        }
      }
    } catch { throw new Error("Recovery storage could not save this library change."); }
    return next;
  });
}

function rescueBeforeExit() {
  if (!active || active.type!=="document" || (active.version===active.saved &&
      !active.pendingMetadata && !active.metadataWrites && !volatileDrafts.has(active.id))) return false;
  if (active.rescuedVersion===active.version && active.rescuedTitle===active.title && active.rescuedStarred===active.starred) return true;
  const {id, title, source, type, starred, hidden, importWarning}=active;
  const item={id:DocModel.uuid(),title,source,type,starred,hidden,importWarning,revision:0,time:Date.now(),emergency:true,originalId:id};
  if (!writeRecovery(item,docTabs.snapshot())) return false;
  active.rescuedVersion=active.version;
  active.rescuedTitle=title;
  active.rescuedStarred=starred;
  return true;
}
