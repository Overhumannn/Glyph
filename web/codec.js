// The worker owns the Rust instance. All document bytes stay in this browser.
function runGlyphCodec() {
  let ready;
  self.onmessage = async ({data}) => {
    if (data.module) {
      let core;
      const view = () => new DataView(core.memory.buffer);
      const wasi = {
        random_get(ptr, length) {
          for (let offset = 0; offset < length; offset += 65536) {
            crypto.getRandomValues(new Uint8Array(core.memory.buffer, ptr + offset, Math.min(65536, length - offset)));
          }
          return 0;
        },
        environ_get() { return 0; },
        environ_sizes_get(count, bytes) {
          view().setUint32(count, 0, true);
          view().setUint32(bytes, 0, true);
          return 0;
        },
        fd_write(fd, vectors, count, written) {
          let size = 0;
          for (let i = 0; i < count; i++) size += view().getUint32(vectors + i * 8 + 4, true);
          view().setUint32(written, size, true);
          return 0;
        },
        proc_exit(code) { throw new Error("Glyph module exited with code " + code); }
      };
      let bytes;
      if (typeof Uint8Array.fromBase64==="function") bytes=Uint8Array.fromBase64(data.module);
      else {
        const binary=atob(data.module); bytes=new Uint8Array(binary.length);
        for (let i=0;i<binary.length;i++) bytes[i]=binary.charCodeAt(i);
      }
      ready = WebAssembly.instantiate(bytes, {wasi_snapshot_preview1: wasi})
        .then(result => {
          core = result.instance.exports;
          if (data.guides?.length) {
            const bytes = new TextEncoder().encode(JSON.stringify(data.guides));
            const ptr = core.prepare_input(bytes.length);
            new Uint8Array(core.memory.buffer,ptr,bytes.length).set(bytes);
            core.convert(8);
          }
          return core;
        });
      return;
    }
    try {
      const core = await ready;
      const ptr = core.prepare_input(data.bytes.byteLength);
      if (!ptr) throw new Error("The file exceeds 128 MiB");
      new Uint8Array(core.memory.buffer, ptr, data.bytes.byteLength).set(data.bytes);
      const success = core.convert(data.operation);
      const result = new Uint8Array(core.memory.buffer, core.output_ptr(), core.output_len()).slice();
      if (!success) throw new Error(new TextDecoder().decode(result));
      self.postMessage({id:data.id, result}, [result.buffer]);
    } catch (error) {
      self.postMessage({id:data.id, error:String(error.message || error)});
    }
  };
}

const glyphImportGuides = JSON.parse(document.getElementById("import-tab-guides").textContent);
const glyphCodec = (() => {
  const pending = new Map();
  let next = 0;
  let worker;
  function start() {
    const url = URL.createObjectURL(new Blob(["(" + runGlyphCodec.toString() + ")()"], {type:"text/javascript"}));
    worker = new Worker(url);
    URL.revokeObjectURL(url);
    worker.onmessage = ({data}) => {
      const task = pending.get(data.id);
      if (!task) return;
      pending.delete(data.id);
      if (data.error) task.reject(new Error(data.error));
      else task.resolve(data.result);
    };
    worker.onerror = event => {
      for (const task of pending.values()) task.reject(new Error(event.message));
      pending.clear();
      worker.terminate();
      worker = undefined;
    };
    worker.postMessage({module:GLYPH_ENGINE,guides:glyphImportGuides});
  }
  return function convert(operation, bytes) {
    if (!worker) start();
    const id = ++next;
    return new Promise((resolve, reject) => {
      pending.set(id, {resolve, reject});
      worker.postMessage({id, operation, bytes}, [bytes.buffer]);
    });
  };
})();
