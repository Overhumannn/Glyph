"use strict";

const draftPrefix = "glyph.recovery.v2.";
const legacyDraftPrefix = "glyph.recovery.v1.";
const recoveryMetadataPrefix = "glyph.recovery.metadata.v2.";
const memoryWarning = "Browser storage is unavailable. Download a copy to keep this draft.";

function recoveryMetadata(id) {
  return JSON.parse(localStorage.getItem(recoveryMetadataPrefix+id)) || {};
}

function readRecoveryEntry(id) {
  try {
    const metadata = recoveryMetadata(id);
    if (metadata.deleted) return;
    const item = JSON.parse(localStorage.getItem(draftPrefix+id) ?? localStorage.getItem(legacyDraftPrefix+id));
    if (!item || item.meta?.id!==id || typeof item.meta.title!=="string" || item.meta.type!=="document" || !item.content?.blocks?.length) return;
    const meta = {...item.meta,...metadata,time:Math.max(item.meta.time || 0,metadata.time || 0)};
    return {meta,content:item.content};
  } catch { /* Keep unreadable or unavailable drafts on disk. */ }
}

function readRecoveryEntries() {
  const ids = new Set();
  const result = new Map();
  try {
    for (let i=0; i<localStorage.length; i++) {
      const key=localStorage.key(i);
      if (key?.startsWith(draftPrefix)) ids.add(key.slice(draftPrefix.length));
      if (key?.startsWith(legacyDraftPrefix)) ids.add(key.slice(legacyDraftPrefix.length));
    }
  } catch { /* Some browser policies deny both stores. */ }
  for (const id of ids) {
    const entry = readRecoveryEntry(id);
    if (entry) result.set(id,entry);
  }
  return result;
}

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

// Only the recovery lock holder or a writer using a brand-new ID can write content.
function writeRecovery(meta, content) {
  if (meta.type!=="document") return false;
  try { localStorage.setItem(draftPrefix+meta.id,JSON.stringify({meta,content})); return true; }
  catch { return false; }
}

function changeRecoveryMetadata(id,change) {
  return withRecoveryLock(() => {
    const entry = readRecoveryEntry(id);
    if (!entry) throw new Error("The document is unavailable or was deleted.");
    const next = change({...entry.meta});
    const key = recoveryMetadataPrefix+id;
    try {
      if (!next) {
        // A tombstone also protects against an older Glyph tab writing a v1 record.
        localStorage.setItem(key,JSON.stringify({deleted:true}));
        localStorage.removeItem(draftPrefix+id);
        localStorage.removeItem(legacyDraftPrefix+id);
      } else {
        const fields = ["title","starred","hidden","trashed","time"].filter(field => next[field] !== entry.meta[field]);
        if (fields.length) {
          const metadata = recoveryMetadata(id);
          for (const field of fields) metadata[field]=next[field] ?? null;
          localStorage.setItem(key,JSON.stringify(metadata));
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
