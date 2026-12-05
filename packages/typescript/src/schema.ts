import { z } from "zod";

export const id = z.string().regex(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/);
const reference = z.strictObject({ target_id: id, relation: z.string().min(1).max(128) });
const requestId = z.string().min(1).max(128).optional();

export const newCase = z.strictObject({
  title: z.string().min(1).max(512),
  request_id: requestId,
});
export const newEntry = z.strictObject({
  case_id: id,
  kind: z.string().min(1).max(128),
  content: z.string().min(1).max(1024 * 1024),
  author: z.string().min(1).max(256),
  references: z.array(reference).max(128).optional(),
  request_id: requestId,
});

export const caseSummary = z.strictObject({
  id,
  title: z.string(),
  created_at: z.string(),
});
export const caseRecord = caseSummary.extend({ schema_version: z.literal(1) });
export const entryRecord = newEntry.omit({ request_id: true }).extend({
  id,
  references: z.array(reference),
  schema_version: z.literal(1),
  created_at: z.string(),
});
export const casePage = z.strictObject({
  cases: z.array(caseSummary),
  next_cursor: id.nullable(),
});
export const historyCursor = z.string().regex(/^[1-9][0-9]{0,18}$/);
export const historyPage = z.strictObject({
  entries: z.array(entryRecord),
  next_cursor: historyCursor.nullable(),
});

export const caseList = z.strictObject({
  query: z.string().min(1).max(512).optional(),
  after: id.optional(),
  limit: z.number().int().min(1).max(1000).optional(),
});
export const historyQuery = z.strictObject({
  case_id: id,
  after: historyCursor.optional(),
  limit: z.number().int().min(1).max(1000).optional(),
});
