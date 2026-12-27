import { execFile } from "node:child_process";
import { resolve } from "node:path";
import { z } from "zod";
import {
  recallQuery, recallPage, rememberBatch, remembered,
  caseList, casePage, caseRecord, caseStatus, caseWithStatus, entryRecord, historyPage,
  publishLesson, lessonView, searchQuery, searchPage, historyQuery, id, newCase, newEntry, publishedStatus, publishStatus,
} from "./schema.js";

export type RecallQuery = z.infer<typeof recallQuery>;
export type RecallPage = z.infer<typeof recallPage>;
export type RememberBatch = z.infer<typeof rememberBatch>;
export type Remembered = z.infer<typeof remembered>;
export type PublishLesson = z.infer<typeof publishLesson>;
export type LessonView = z.infer<typeof lessonView>;
export type SearchQuery = z.infer<typeof searchQuery>;
export type SearchPage = z.infer<typeof searchPage>;
export type Case = z.infer<typeof caseRecord>;
export type CaseStatus = z.infer<typeof caseStatus>;
export type CaseWithStatus = z.infer<typeof caseWithStatus>;
export type PublishStatus = z.infer<typeof publishStatus>;
export type PublishedStatus = z.infer<typeof publishedStatus>;
export type CasePage = z.infer<typeof casePage>;
export type Entry = z.infer<typeof entryRecord>;
export type HistoryPage = z.infer<typeof historyPage>;
export type NewCase = z.infer<typeof newCase>;
export type NewEntry = z.infer<typeof newEntry>;
export type CaseList = z.infer<typeof caseList>;
export type HistoryQuery = z.infer<typeof historyQuery>;

export class OphiError extends Error {
  constructor(public readonly code: string, message: string) {
    super(message);
    this.name = "OphiError";
  }
}

export interface OphiOptions {
  db: string;
  executable?: string;
  allowWrite?: boolean;
  evidenceCases?: string[];
}

const MAX_INPUT_BYTES = 1024 * 1024;
const cliError = z.object({
  protocol_version: z.literal(1),
  error: z.object({ code: z.string(), message: z.string() }),
});

function parseJson(value: string): unknown {
  try {
    return JSON.parse(value);
  } catch {
    return undefined;
  }
}

function parse<T>(schema: z.ZodType<T>, value: unknown): T {
  const result = schema.safeParse(value);
  if (!result.success) {
    throw new OphiError("invalid_input", result.error.message);
  }
  return result.data;
}

export class OphiClient {
  readonly #executable: string;
  readonly #db: string;
  readonly #sourceArgs: string[];
  readonly #allowWrite: boolean;

  constructor(options: OphiOptions) {
    if (!options.db.trim()) throw new OphiError("invalid_input", "A database path is required");
    this.#sourceArgs = parse(z.array(id), options.evidenceCases ?? []).map(source => `--allow-source=${source}`);
    this.#db = resolve(options.db);
    this.#executable = options.executable ?? "ophi";
    this.#allowWrite = options.allowWrite ?? false;
  }

  async recall(input: RecallQuery): Promise<RecallPage> {
    return this.#run(["case", "recall"], recallPage, parse(recallQuery, input));
  }

  async remember(input: RememberBatch): Promise<Remembered> {
    this.#requireWrite();
    return this.#run(["case", "remember"], remembered, parse(rememberBatch, input));
  }

  async publishLesson(input: PublishLesson): Promise<Entry> {
    this.#requireWrite();
    return this.#run(["case", "publish-lesson", ...this.#sourceArgs], entryRecord, parse(publishLesson, input));
  }

  async getLesson(caseId: string, entryId: string): Promise<LessonView> {
    return this.#run(["case", "lesson", parse(id, caseId), parse(id, entryId), ...this.#sourceArgs], lessonView);
  }

  async searchEntries(options: SearchQuery): Promise<SearchPage> {
    const { case_id, query, kind, limit = 10 } = parse(searchQuery, options);
    const args = ["case", "search", case_id, `--query=${query}`, `--limit=${limit}`];
    if (kind !== undefined) args.push(`--kind=${kind}`);
    return this.#run(args, searchPage);
  }

  async listCases(options: CaseList = {}): Promise<CasePage> {
    const { query, after, limit = 100 } = parse(caseList, options);
    const args = ["case", "list", `--limit=${limit}`];
    if (query !== undefined) args.push(`--query=${query}`);
    if (after !== undefined) args.push(`--after=${after}`);
    return this.#run(args, casePage);
  }

  async getCase(caseId: string): Promise<Case> {
    return this.#run(["case", "get", parse(id, caseId)], caseRecord);
  }

  async getCaseWithStatus(caseId: string): Promise<CaseWithStatus> {
    return this.#run(["case", "get", parse(id, caseId), "--include-status"], caseWithStatus);
  }

  async getHistory(options: HistoryQuery): Promise<HistoryPage> {
    const { case_id, after, limit = 10, order } = parse(historyQuery, options);
    const args = ["case", "history", case_id, `--limit=${limit}`];
    if (after !== undefined) args.push(`--after=${after}`);
    if (order !== undefined) args.push(`--order=${order.replace("_", "-")}`);
    return this.#run(args, historyPage);
  }

  async getEntry(entryId: string): Promise<Entry> {
    return this.#run(["entry", "get", parse(id, entryId)], entryRecord);
  }

  async createCase(input: NewCase): Promise<Case> {
    this.#requireWrite();
    return this.#run(["case", "create"], caseRecord, parse(newCase, input));
  }

  async appendEntry(input: NewEntry): Promise<Entry> {
    this.#requireWrite();
    return this.#run(["entry", "append"], entryRecord, parse(newEntry, input));
  }

  async publishStatus(input: PublishStatus): Promise<PublishedStatus> {
    this.#requireWrite();
    return this.#run(["case", "publish-status"], publishedStatus, parse(publishStatus, input));
  }

  #requireWrite(): void {
    if (!this.#allowWrite) throw new OphiError("read_only", "Writes require allowWrite");
  }

  async #run<T>(args: string[], schema: z.ZodType<T>, input?: object): Promise<T> {
    const payload = input === undefined ? "" : JSON.stringify(input);
    if (Buffer.byteLength(payload) > MAX_INPUT_BYTES) {
      throw new OphiError("invalid_input", "Request exceeds 1 MiB");
    }

    const flags = [`--db=${this.#db}`];
    // Reads in a write-enabled session can initialize or migrate the database.
    if (!this.#allowWrite) flags.push("--read-only");

    const stdout = await new Promise<string>((resolve, reject) => {
      const child = execFile(
        this.#executable,
        [...flags, ...args],
        { encoding: "utf8", maxBuffer: 16 * 1024 * 1024, timeout: 30_000, windowsHide: true },
        (error, stdout, stderr) => {
          if (!error) {
            resolve(stdout);
            return;
          }
          const result = cliError.safeParse(parseJson(stderr));
          if (result.success) {
            reject(new OphiError(result.data.error.code, result.data.error.message));
          } else if (error.code === "ENOENT") {
            reject(new OphiError("cli_unavailable", "Cannot start ophi. Check the executable path."));
          } else if (error.code === "ERR_CHILD_PROCESS_STDIO_MAXBUFFER") {
            reject(new OphiError("response_too_large", "CLI response exceeds 16 MiB. Use a smaller page."));
          } else {
            reject(new OphiError("cli_failed", "ophi did not return a valid response. A timed-out write may have committed."));
          }
        },
      );
      // execFile reports child failures and exit status. Ignore a pipe closed early.
      child.stdin?.on("error", () => {});
      child.stdin?.end(payload);
    });

    const result = z.object({ protocol_version: z.literal(1), data: schema }).safeParse(parseJson(stdout));
    if (!result.success) {
      throw new OphiError("invalid_protocol", "Unexpected response from ophi. Use CLI v0.2 or later.");
    }
    return result.data.data;
  }
}
