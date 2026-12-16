// Desktop projects use revision-checked native writes. Browser library entries
// and unsaved drafts use separate stores scoped to this application's origin.
function database() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("noesis.projects.v1", 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore("library");
      request.result.createObjectStore("drafts");
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

export function projectFiles(call, download) {
  let db;
  async function transaction(name, operation) {
    // Retry a failed open next time instead of remembering the failure.
    db ??= database().catch((e) => {
      db = undefined;
      throw e;
    });
    const connection = await db;
    return new Promise((resolve, reject) => {
      const tx = connection.transaction(name, "readwrite");
      let value, error;
      tx.oncomplete = () => resolve(value);
      tx.onabort = () => reject(error ?? tx.error);
      operation(
        tx.objectStore(name),
        (result) => {
          value = result;
        },
        (reason) => {
          error = new Error(reason);
          tx.abort();
        },
      );
    });
  }
  const keys = (name) =>
    transaction(name, (store, done) => {
      store.getAllKeys().onsuccess = (e) => done(e.target.result);
    });
  const read = (name, key) =>
    transaction(name, (store, done, fail) => {
      store.get(key).onsuccess = (e) => {
        if (!e.target.result) fail("The file is missing. Refresh the library or save a copy.");
        else done(e.target.result);
      };
    });
  return {
    drafts: () => keys("drafts"),
    recover: (id) => read("drafts", id),
    backup: (state) => transaction("drafts", (store) => store.put(state, state.id)),
    forget: (id) => transaction("drafts", (store) => store.delete(id)),
    list: async () =>
      download
        ? { directory: "Browser library · this origin only", files: await keys("library") }
        : call("projectFiles", {}),
    open: (file) => (download ? read("library", file) : call("projectOpen", { file })),
    save: async (request) => {
      if (!download) return call("projectSave", request);
      await call("projectValidate", { project: request.project });
      return transaction("library", (store, done, fail) => {
        store.get(request.file).onsuccess = (e) => {
          if (e.target.result?.revision !== request.revision) {
            fail("File changed, missing or already present. Reload or save under a new name.");
            return;
          }
          const saved = { ...request, revision: crypto.randomUUID() };
          store.put(saved, request.file);
          done(saved);
        };
      });
    },
    export: async (name, data) => {
      const contents = JSON.stringify(data, null, 2);
      if (download) {
        download(contents, name);
        return "Download requested · " + name;
      }
      return "Saved to " + (await call("export", { name, contents })).path;
    },
  };
}
