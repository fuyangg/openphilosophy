// Optional local solver. Copy next to the temporary node_modules (see README).
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { createInterface } from "node:readline";
import { getLlama, LlamaChatSession } from "node-llama-cpp";

const modelPath = process.argv[2];
const hash = createHash("sha256");
for await (const chunk of createReadStream(modelPath)) hash.update(chunk);
const sha256 = hash.digest("hex");
const llama = await getLlama({ gpu: false, build: "never", logLevel: "error" });
const model = await llama.loadModel({ modelPath });
const context = await model.createContext({ contextSize: 1024, threads: 4 });
const grammar = await llama.createGrammar({ grammar: "root ::= [ABC]" });
const sequence = context.getSequence();
for await (const line of createInterface({ input: process.stdin })) {
  await sequence.clearHistory();
  const session = new LlamaChatSession({ contextSequence: sequence });
  const before = sequence.tokenMeter.getState();
  const start = performance.now();
  const { id, prompt } = JSON.parse(line);
  const answer = await session.prompt(prompt, { grammar, temperature: 0, maxTokens: 1 });
  const ms = performance.now() - start;
  const { usedInputTokens, usedOutputTokens } = sequence.tokenMeter.diff(before);
  console.log(JSON.stringify({ id, answer, ms, sha256, input: usedInputTokens, output: usedOutputTokens }));
  session.dispose();
}
await context.dispose();
