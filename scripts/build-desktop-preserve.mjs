// Rebuild every time, but keep identical assets' mtimes so Cargo can reuse the
// binary that embeds them. Never infer freshness from a partial list of inputs.
import { build } from "vite";
import { mkdir, readdir, readFile, copyFile, rm, mkdtemp, lstat } from "node:fs/promises";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";

export async function syncTree(source, destination) {
  await mkdir(destination, { recursive: true });
  const entries = await readdir(source, { withFileTypes: true });
  const names = new Set(entries.map((entry) => entry.name));
  for (const entry of await readdir(destination)) {
    if (!names.has(entry)) await rm(join(destination, entry), { recursive: true, force: true });
  }
  for (const entry of entries) {
    const from = join(source, entry.name);
    const to = join(destination, entry.name);
    const existing = await lstat(to).catch((error) => {
      if (error.code !== "ENOENT") throw error;
      return null;
    });
    if (existing && (existing.isSymbolicLink() || existing.isDirectory() !== entry.isDirectory())) {
      await rm(to, { recursive: true, force: true });
    }
    if (entry.isDirectory()) {
      await syncTree(from, to);
    } else {
      const content = await readFile(from);
      const previous = await readFile(to).catch((error) => {
        if (error.code !== "ENOENT") throw error;
        return null;
      });
      if (!previous || !content.equals(previous)) await copyFile(from, to);
    }
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = fileURLToPath(new URL("../", import.meta.url));
  const temporaryRoot = join(root, "target", "frontend-build");
  await mkdir(temporaryRoot, { recursive: true });
  const staging = await mkdtemp(join(temporaryRoot, "dist-"));
  try {
    await build({ configFile: join(root, "apps/desktop/vite.config.ts"), build: { outDir: staging } });
    await syncTree(staging, join(root, "dist"));
  } finally {
    await rm(staging, { recursive: true, force: true });
  }
}
