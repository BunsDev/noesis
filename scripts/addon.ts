import { copyFileSync, renameSync } from "node:fs";

const lib = process.platform === "darwin" ? "libnoesis_bindings.dylib" : "libnoesis_bindings.so";
const dest = "packages/sdk/noesis.node";
copyFileSync(`target/${process.argv[2] ?? "debug"}/${lib}`, `${dest}.tmp`);
renameSync(`${dest}.tmp`, dest);
