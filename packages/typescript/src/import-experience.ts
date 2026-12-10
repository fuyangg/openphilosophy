#!/usr/bin/env node
import { createReadStream } from "node:fs";
import { parseArgs } from "node:util";
import { OphiClient } from "./client.js";
import { experienceTarget, importExperience, MAX_REPORT_BYTES } from "./experience.js";

async function main() {
  const { values } = parseArgs({
    options: {
      db: { type: "string" },
      ophi: { type: "string" },
      case: { type: "string" },
      repository: { type: "string" },
      report: { type: "string" },
      help: { type: "boolean", short: "h" },
    },
  });
  if (values.help) {
    console.log("Usage: ophi-import-experience --db PATH --case UUID --repository github.com/owner/repo --report PATH [--ophi PATH]");
    return;
  }
  if (!values.db?.trim() || !values.report) throw new Error("Specify --db and --report.");
  const target = experienceTarget.parse({ caseId: values.case, repository: values.repository });
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of createReadStream(values.report)) {
    size += chunk.length;
    if (size > MAX_REPORT_BYTES) throw new Error("Report file exceeds 256 KiB.");
    chunks.push(chunk);
  }
  const report: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(Buffer.concat(chunks)));
  const client = new OphiClient({ db: values.db, executable: values.ophi, allowWrite: true });
  console.log(JSON.stringify(await importExperience(client, target, report)));
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
});
