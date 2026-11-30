import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, mkdir, writeFile, readFile, stat, utimes, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { syncTree } from "./build-desktop-preserve.mjs";

test("retains identical assets, updates edits, and removes obsolete chunks", async () => {
  const root = await mkdtemp(join(tmpdir(), "dbx-assets-"));
  try {
    const source = join(root, "source");
    const destination = join(root, "dist");
    await mkdir(source);
    await writeFile(join(source, "index.html"), "original");
    await writeFile(join(source, "old.js"), "old chunk");
    await syncTree(source, destination);
    const oldTime = new Date("2000-01-01T00:00:00Z");
    await utimes(join(destination, "index.html"), oldTime, oldTime);
    await syncTree(source, destination);
    assert.equal((await stat(join(destination, "index.html"))).mtimeMs, oldTime.getTime());
    await writeFile(join(source, "index.html"), "updated");
    await rm(join(source, "old.js"));
    await mkdir(join(source, "assets"));
    await writeFile(join(source, "assets", "new.js"), "new chunk");
    await syncTree(source, destination);
    assert.equal(await readFile(join(destination, "index.html"), "utf8"), "updated");
    assert.equal(await readFile(join(destination, "assets", "new.js"), "utf8"), "new chunk");
    await assert.rejects(stat(join(destination, "old.js")), { code: "ENOENT" });
    // Vite's public assets can change from a directory to a file or vice versa.
    await rm(join(source, "assets"), { recursive: true });
    await writeFile(join(source, "assets"), "file now");
    await syncTree(source, destination);
    assert.equal(await readFile(join(destination, "assets"), "utf8"), "file now");
    await rm(join(source, "assets"));
    await mkdir(join(source, "assets"));
    await syncTree(source, destination);
    assert.ok((await stat(join(destination, "assets"))).isDirectory());
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
