// Node.js 22+. Read the delegated key from standard input so it stays out of argv.
import { readFileSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { setTimeout as wait } from "node:timers/promises";
import { reader } from "./reader-api.mjs";

async function main(address, command, name, destination) {
  const client = reader(address, readFileSync(0, "utf8").trim());
  const { permission, pageSize } = await client.access();
  if (command === "follow" || command === "state") {
    if (permission !== "live") throw new Error("liveKeyRequired");
    for (;;) {
      const { id, ply, last, clock, running, fen, result } = await client.state();
      console.log(JSON.stringify({ id, ply, last, clock, running, fen, result }));
      if (command === "state" || result !== "*") return;
      await wait(1000);
    }
  }
  if (command === "games" || command === "export") {
    if (permission !== "library" || !pageSize) throw new Error("libraryKeyRequired");
    if (command === "games") {
      for (let offset = 0; ; ) {
        const batch = await client.games(offset);
        for (const file of batch) console.log(JSON.stringify(file));
        if (batch.length < pageSize) return;
        offset += batch.length;
      }
    }
    if (name && destination) {
      await writeFile(destination, await client.pgn(name), { flag: "wx", mode: 0o600 });
      return;
    }
  }
  throw new Error(
    "usage: reader.mjs http://HOST:PORT/ state|follow|games|export [NAME DESTINATION]",
  );
}
try {
  await main(...process.argv.slice(2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
