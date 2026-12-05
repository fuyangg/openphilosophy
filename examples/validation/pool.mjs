import assert from "node:assert/strict";

function simulate({ capacity = 2, requests, hold = 1, timeout = 3, leak = false }) {
  const active = [];
  const waiting = requests.map(([arrival, fails]) => ({ arrival, fails }));
  const result = { completed: 0, failures: 0, timedOut: 0, held: 0, peak: 0 };
  // Logical ticks keep the experiment reproducible on slow and fast machines.
  for (let tick = 0; tick <= 20; tick++) {
    for (let i = active.length - 1; i >= 0; i--) {
      const lease = active[i];
      if (lease.release !== tick) continue;
      if (lease.fails) result.failures++;
      else result.completed++;
      if (lease.fails && leak) lease.release = Infinity;
      else active.splice(i, 1);
    }
    while (waiting.length && waiting[0].arrival <= tick) {
      const request = waiting[0];
      if (tick - request.arrival >= timeout) {
        result.timedOut++;
      } else if (active.length < capacity) {
        active.push({ ...request, release: tick + hold });
        result.peak = Math.max(result.peak, active.length);
      } else {
        break;
      }
      waiting.shift();
    }
  }
  assert.equal(waiting.length, 0);
  assert.ok(active.every(({ release }) => release === Infinity));
  result.held = active.length;
  assert.equal(result.completed + result.failures + result.timedOut, requests.length);
  return result;
}

const failuresThenProbe = [[0, true], [0, true], [2, false]];
const burst = [[0, false], [0, false], [0, false], [0, false]];
const metrics = ({ completed, failures, timedOut, held, peak }) =>
  `completed=${completed}, handler_failures=${failures}, acquire_timeouts=${timedOut}, held_after_drain=${held}, peak=${peak}`;

export const pool = {
  title: "Connection pool timeouts after handler failures",
  query: "Connection pool timeouts",
  stages: [
    {
      author: "incident-reproduction",
      run() {
        const baseline = simulate({ requests: failuresThenProbe, leak: true });
        assert.deepEqual(baseline, { completed: 0, failures: 2, timedOut: 1, held: 2, peak: 2 });
        return [
          ["Symptom", "observation", "A healthy probe times out acquiring a connection after two failed handlers."],
          ["Reproduction setup", "method", "Use a deterministic pool of capacity 2 and a logical clock. Two handlers acquire at tick 0 and fail at tick 1. A healthy probe arrives at tick 2 with an acquire timeout of 3 ticks."],
          ["Original baseline", "experiment", `Baseline with missing release on the error path: ${metrics(baseline)}.`, { uses: ["Reproduction setup"], reproduces: ["Symptom"] }],
          ["Timeout-only explanation", "hypothesis", "The probe might just need a longer acquire deadline.", { explains: ["Symptom"], based_on: ["Original baseline"] }],
        ];
      },
    },
    {
      author: "timeout-experiment",
      run() {
        const longer = simulate({ requests: failuresThenProbe, leak: true, timeout: 9 });
        assert.equal(longer.timedOut, 1);
        assert.equal(longer.held, 2);
        const healthy = simulate({ requests: [[0, false], [0, false], [2, false]], leak: true });
        assert.equal(healthy.completed, 3);
        return [
          ["Longer deadline run", "experiment", `Tripling the acquire deadline changes the wait but leaves the failure: ${metrics(longer)}.`, { tests: ["Timeout-only explanation"], uses: ["Reproduction setup"] }],
          ["Deadline conclusion", "correction", "The longer deadline does not let the probe acquire a lease. Both leases remain occupied after the handlers finish.", { supersedes: ["Timeout-only explanation"], based_on: ["Longer deadline run"] }],
          ["Healthy-traffic control", "experiment", `With the same arrivals and successful handlers: ${metrics(healthy)}.`, { compares: ["Original baseline"] }],
          ["Leak explanation", "hypothesis", "The error path retains leases after handler completion. Releasing on both exit paths should restore the probe.", { based_on: ["Deadline conclusion", "Healthy-traffic control"] }],
        ];
      },
    },
    {
      author: "fix-experiment",
      run() {
        const fixed = simulate({ requests: failuresThenProbe, leak: false });
        assert.deepEqual(fixed, { completed: 1, failures: 2, timedOut: 0, held: 0, peak: 2 });
        return [
          ["Release on failure", "proposal", "Use unconditional lease release when handlers complete, including after exceptions.", { addresses: ["Leak explanation"] }],
          ["Fixed-error-path run", "experiment", `Keeping arrivals, capacity, and deadline unchanged: ${metrics(fixed)}.`, { tests: ["Release on failure"], compares: ["Original baseline"] }],
          ["Recovered probe", "finding", "The healthy probe completes and the pool drains. The two intentional handler errors remain visible.", { based_on: ["Fixed-error-path run"] }],
          ["Overbroad fix claim", "hypothesis", "Maybe unconditional release is enough to eliminate acquire timeouts for all traffic.", { based_on: ["Recovered probe"] }],
        ];
      },
    },
    {
      author: "load-experiment",
      run() {
        const loaded = simulate({ requests: burst, hold: 4 });
        const faster = simulate({ requests: burst, hold: 2 });
        assert.deepEqual(loaded, { completed: 2, failures: 0, timedOut: 2, held: 0, peak: 2 });
        assert.equal(faster.completed, 4);
        return [
          ["Healthy burst run", "experiment", `Four healthy requests arrive at tick 0 with a 4-tick hold: ${metrics(loaded)}.`, { tests: ["Overbroad fix claim"] }],
          ["Saturation distinction", "correction", "Busy leases can outlast the acquire deadline during a healthy burst. Here every lease returns, unlike the error-path leak.", { supersedes: ["Overbroad fix claim"], compares: ["Healthy burst run", "Original baseline"] }],
          ["Shorter holds run", "experiment", `Changing the healthy burst to 2-tick holds: ${metrics(faster)}.`, { compares: ["Healthy burst run"] }],
          ["Separate investigations", "finding", "Investigate leaks with the held-after-drain count and distinguish saturation with timing and peak occupancy.", { based_on: ["Saturation distinction", "Shorter holds run", "Fixed-error-path run"] }],
        ];
      },
    },
    {
      author: "incident-review",
      run() {
        for (const capacity of [2, 3, 4]) {
          for (const hold of [1, 2]) {
            const requests = Array.from({ length: capacity }, () => [0, true]);
            requests.push([hold + 1, false]);
            const original = simulate({ capacity, hold, requests, leak: true });
            const fixed = simulate({ capacity, hold, requests });
            assert.equal(original.held, capacity);
            assert.equal(original.timedOut, 1);
            assert.equal(fixed.held, 0);
            assert.equal(fixed.completed, 1);
            assert.equal(fixed.failures, capacity);
          }
        }
        return [
          ["Error-path regression sweep", "verification", "Ran capacity 2, 3, and 4 with hold durations 1 and 2 ticks. Every leaking variant stranded the probe. Every fixed variant released all leases and completed the probe.", { checks: ["Fixed-error-path run", "Leak explanation"] }],
          ["Incident decision", "decision", "Adopt unconditional release for the error path. Track healthy load tests separately and retain the timeout-only and universal-fix claims in the investigation history.", { based_on: ["Error-path regression sweep", "Saturation distinction"] }],
          ["Scope of reproduction", "limitation", "This is a deterministic pool model. Production cancellation, scheduler timing, and driver behavior require separate measurements.", { qualifies: ["Incident decision"] }],
          ["Next debugging question", "question", "Do timeout and cancellation in the production driver return leases on every exit path?", { based_on: ["Scope of reproduction"] }],
        ];
      },
    },
  ],
};
