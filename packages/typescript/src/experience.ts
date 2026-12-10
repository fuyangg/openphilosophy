import { createHash } from "node:crypto";
import { setTimeout } from "node:timers/promises";
import { z } from "zod";
import { OphiClient, OphiError } from "./client.js";
import { id, newEntry } from "./schema.js";

export const MAX_REPORT_BYTES = 256 * 1024;
const items = z.array(z.string().trim().min(1).max(4000)).max(20);
const repository = z.string().max(255).regex(/^github\.com\/[a-z0-9-]+\/[a-z0-9_.-]+$/);
const categories = {
  observations: items,
  decisions: items,
  failed_attempts: items,
  verification_results: items,
  lessons_learned: items,
  openphilosophy_feedback: items,
};

export const experienceReport = z.strictObject({
  schema_version: z.literal(1),
  repository,
  task_id: z.string().trim().min(1).max(200),
  commit_sha: z.string().regex(/^[a-f0-9]{40}$/),
  pull_request: z.number().int().positive().nullable(),
  source: z.strictObject({
    kind: z.enum(["codex-cloud", "github-backfill"]),
    reference: z.string().trim().min(1).max(500),
  }),
  ...categories,
}).refine(report => Object.keys(categories).some(key =>
  report[key as keyof typeof categories].length > 0), "Include at least one experience item");

export const experienceTarget = z.strictObject({ repository, caseId: id });

export function prepareExperience(target: z.infer<typeof experienceTarget>, input: unknown) {
  const result = experienceReport.safeParse(input);
  if (!result.success) {
    throw new OphiError("invalid_report", result.error.issues.map(issue =>
      `${issue.path.join(".") || "report"}: ${issue.message}`).join("; "));
  }
  const report = result.data;
  if (report.repository !== target.repository) {
    throw new OphiError("repository_mismatch", "Report repository differs from the configured repository.");
  }

  // Zod emits keys in schema order, independent of the sender's JSON key order.
  const content = JSON.stringify(report);
  if (Buffer.byteLength(content) > MAX_REPORT_BYTES) {
    throw new OphiError("invalid_report", "Canonical report exceeds 256 KiB.");
  }
  const digest = createHash("sha256").update(target.caseId).update("\0").update(content).digest("hex");
  return newEntry.parse({
    case_id: target.caseId,
    kind: "cloud_experience",
    author: report.source.kind,
    content,
    request_id: `experience-v1:${digest}`,
  });
}

export async function importExperience(
  client: OphiClient, target: z.infer<typeof experienceTarget>, input: unknown,
) {
  const entry = prepareExperience(target, input);
  for (const delay of [0, 250, 1000]) {
    await setTimeout(delay);
    try {
      const result = await client.appendEntry(entry);
      return { entry_id: result.id, request_id: entry.request_id };
    } catch (error) {
      if (!(error instanceof OphiError) || !["cli_failed", "storage_error"].includes(error.code)
        || delay === 1000) throw error;
    }
  }
  throw new Error("Retry loop exhausted");
}
