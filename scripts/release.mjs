// Usage: npm run release -- 0.2.0
// Sets the version everywhere, commits, tags v<version> and pushes; GitHub Actions does the rest.
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(v ?? "")) {
  console.error("用法：npm run release -- 0.2.0");
  process.exit(1);
}
const sh = (c) => execSync(c, { stdio: "inherit" });
if (execSync("git status --porcelain").toString().trim()) {
  console.error("有未提交的改动，先提交再发布。");
  process.exit(1);
}

const edit = (file, f) => writeFileSync(file, f(readFileSync(file, "utf8")));
const json = (file) => edit(file, (s) => s.replace(/("version"\s*:\s*")[^"]+(")/, `$1${v}$2`));
json("package.json");
json("src-tauri/tauri.conf.json");
edit("src-tauri/Cargo.toml", (s) => s.replace(/^version = "[^"]+"/m, `version = "${v}"`));
sh("npm install --package-lock-only --silent");
sh("cargo update -p pocket --manifest-path src-tauri/Cargo.toml --offline");

sh("git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock");
sh(`git commit -m "Release v${v}"`);
sh(`git tag v${v}`);
sh("git push");
sh(`git push origin v${v}`);
console.log(`已推送 v${v}，GitHub Actions 正在编译发布。`);
