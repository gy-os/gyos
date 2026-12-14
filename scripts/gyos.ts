const tasks: Record<string, [string, string, ...string[]]> = {
  "help": ["List commands","help"],
  "doctor": ["Inspect Windows and Debian WSL","doctor"],
  "setup": ["Check host dependencies (-Install to install)","setup"],
  "check": ["Run Rust and package checks","check"],
  "preview": ["Preview native GTK windows in WSLg","preview"],
  "build": ["Build signed Dev packages locally","dev-update"],
  "dev": ["Build and serve the Dev feed","dev-update","-Serve"],
  "update": ["Build a Stable patch locally (-Publish to push the feed)","update"],
  "publish": ["Publish the staged signed feeds to GitHub Pages","scripts/Publish-Repo"],
  "promote": ["Promote a tested Dev pair (-DevVersion X.Y.Z~dev.N)","promote"],
  "iso": ["Build the current live ISO","iso"],
  "release": ["Full ISO release with BIOS and UEFI checks","release"],
  "run": ["Open a project VM","run"],
  "test:vm": ["Run visible QEMU checks","test","-Tcg"],
  "test:vmware": ["Run visible VMware checks","test","-Backend","VMware","-Gui"],
  "clean": ["Remove live build cache (-WhatIf to preview)","clean"],
};

const [name = "help", ...args] = Bun.argv.slice(2);
if (!Object.hasOwn(tasks, name)) {
  console.error("Unknown task. See bun run help.");
  process.exit(2);
}
if (name === "help") {
  console.log("GYos  |  bun run <task> [PowerShell options]\n");
  for (const [key, [description]] of Object.entries(tasks)) {
    console.log("  " + key.padEnd(16) + description);
  }
  process.exit(0);
}

const [description, script, ...defaults] = tasks[name];
const shell = Bun.which("pwsh") ?? "powershell.exe";
const start = performance.now();
console.log("\nGYos  |  " + description);
console.log("  " + [script + ".ps1", ...defaults, ...args].join(" ") + "\n");
const child = Bun.spawn([shell, "-NoProfile", "-File", script + ".ps1", ...defaults, ...args], {
  cwd: import.meta.dir + "/..",
  stdin: "inherit", stdout: "inherit", stderr: "inherit",
});
const code = await child.exited;
const seconds = ((performance.now() - start) / 1000).toFixed(1);
console.log(`\nGYos  |  ${name}  |  ${code ? "FAILED (" + code + ")" : "OK"}  |  ${seconds}s`);
process.exit(code);
