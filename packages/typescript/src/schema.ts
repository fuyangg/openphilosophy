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
const statusItems = z.array(z.strictObject({
  text: z.string().min(1).max(1000),
  entry_ids: z.array(id).min(1).max(128),
})).max(20);
export const caseStatus = z.strictObject({
  conclusions: statusItems,
  completed: statusItems,
  open_items: statusItems,
});
export const publishStatus = z.strictObject({
  case_id: id,
  author: z.string().min(1).max(256),
  status: caseStatus,
  request_id: requestId,
});
export const publishedStatus = caseStatus.extend({ entry_id: id, created_at: z.string() });
export const caseWithStatus = caseRecord.extend({
  current_status: publishedStatus.nullable(),
  has_newer_entries: z.boolean(),
});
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
export const historyCursor = z.string().regex(/^(?:newest:)?[1-9][0-9]{0,18}$/);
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
  order: z.enum(["oldest_first", "newest_first"]).optional(),
});

export const searchQuery = z.strictObject({
  case_id: id, query: z.string().min(1).max(512),
  kind: z.string().min(1).max(128).optional(),
  limit: z.number().int().min(1).max(1000).optional(),
});
const searchHit = z.strictObject({
  entry_id: id, case_id: id, kind: z.string(), created_at: z.string(),
  excerpt: z.string(), references: z.array(reference),
});
export const searchPage = z.strictObject({
  hits: z.array(searchHit),
  backend: z.enum(["scan", "fts5"]),
  index_state: z.enum(["bypassed", "missing", "unavailable", "current", "stale"]),
});

const locator = z.strictObject({ case_id: id, entry_id: id });
const lesson = z.strictObject({
  statement: z.string().min(1).max(4096),
  applies_when: z.string().min(1).max(2048),
  limitations: z.string().min(1).max(2048),
  evidence_ids: z.array(id).min(1).max(128),
  supersedes: id.nullable().optional(),
  external_evidence: z.array(locator).max(8).optional(),
});
export const publishLesson = z.strictObject({
  case_id: id, author: z.string().min(1).max(256), lesson, request_id: requestId,
});
export const lessonView = locator.extend({
  author: z.string(), created_at: z.string(), lesson,
  follow_ups: z.array(z.strictObject({
    entry_id: id, relation: z.enum(["verifies", "contradicts", "supersedes"]),
    kind: z.string(), created_at: z.string(),
  })),
  has_more_follow_ups: z.boolean(),
  resolved_evidence: z.array(searchHit),
});

const recallCursor = z.string().regex(/^[1-8]:[1-9][0-9]{0,18}$/);
export const recallQuery = z.strictObject({
  case_id: id,
  task: z.string().min(1).max(512),
  budget_tokens: z.number().int().min(512).max(8192).optional(),
  limit: z.number().int().min(1).max(10).optional(),
  after: recallCursor.optional(),
});
const correction = z.strictObject({
  entry_id: id, relation: z.enum(["contradicts", "supersedes"]), excerpt: z.string(),
});
export const recallPage = z.strictObject({
  status_id: id.nullable(),
  has_newer_entries: z.boolean(),
  next_cursor: recallCursor.nullable(),
  hits: z.array(z.strictObject({
    entry_id: id, kind: z.string(), excerpt: z.string(),
    evidence_ids: z.array(id), corrections: z.array(correction), more_links: z.boolean(),
  })),
});

const additions = z.array(z.strictObject({
  text: z.string().min(1).max(1000),
  entry_ids: z.array(id).max(128).optional(),
  change_indices: z.array(z.number().int().min(0).max(15)).max(16).optional(),
})).max(20).optional();
export const rememberBatch = z.strictObject({
  case_id: id, batch_id: id, author: newEntry.shape.author,
  changes: z.array(newEntry.pick({ kind: true, content: true, references: true })).min(1).max(16),
  status_delta: z.strictObject({
    base_status_id: id.optional(),
    conclusions: additions, completed: additions, open_items: additions,
    resolve_open_items: z.array(z.number().int().min(0).max(19)).max(20).optional(),
  }).optional(),
});
export const remembered = z.strictObject({ entry_ids: z.array(id), status_id: id.nullable() });
