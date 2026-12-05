import assert from "node:assert/strict";

const unknot = [[0, 1n]];
const trefoil = [[-1, 1n], [0, -1n], [1, 1n]];
const figureEight = [[-1, -1n], [0, 3n], [1, -1n]];
const cinquefoil = [[-2, 1n], [-1, -1n], [0, 1n], [1, -1n], [2, 1n]];

function derivative(polynomial) {
  return polynomial.filter(([power]) => power !== 0)
    .map(([power, coefficient]) => [power - 1, coefficient * BigInt(power)]);
}

function atOne(polynomial) {
  return polynomial.reduce((sum, [, coefficient]) => sum + coefficient, 0n);
}

function product(left, right) {
  const coefficients = new Map();
  for (const [a, x] of left) {
    for (const [b, y] of right) {
      coefficients.set(a + b, (coefficients.get(a + b) ?? 0n) + x * y);
    }
  }
  return [...coefficients];
}

function surgeryValue(polynomial, sign = 1n) {
  assert.equal(atOne(polynomial), 1n);
  const coefficients = new Map(polynomial);
  assert.ok(polynomial.every(([power, coefficient]) => coefficients.get(-power) === coefficient),
    "Surgery formula requires the symmetrized polynomial");
  const twiceValue = atOne(derivative(derivative(polynomial)));
  assert.equal(twiceValue % 2n, 0n);
  return sign * twiceValue / 2n;
}

export const casson = {
  title: "Casson surgery calculation and normalization",
  query: "Casson surgery",
  stages: [
    {
      author: "mathematics-bench",
      run() {
        return [
          ["Surgery convention", "assumption", "Use lambda(S³)=0 and lambda(S³_{1/n}(K))=n Δ''(1)/2 with the usual meridian and Seifert longitude and the orientation induced from S³. Use Δ(t)=Δ(t⁻¹) and Δ(1)=1."],
          ["Polynomial inputs", "evidence", "Symmetric inputs: unknot 1, right-handed trefoil t⁻¹−1+t, figure-eight 3−t⁻¹−t, and T(2,5) t⁻²−t⁻¹+1−t+t²."],
          ["Trefoil result", "observation", `Exact Laurent differentiation gives +1 surgery value ${surgeryValue(trefoil)}.`, { uses: ["Surgery convention", "Polynomial inputs"] }],
          ["Unknot control", "observation", `The constant polynomial gives ${surgeryValue(unknot)} for +1 surgery. This matches the normalization on S³.`, { uses: ["Surgery convention", "Polynomial inputs"] }],
        ];
      },
    },
    {
      author: "normalization-review",
      run() {
        const shifted = trefoil.map(([power, coefficient]) => [power + 2, coefficient]);
        const raw = atOne(derivative(derivative(shifted))) / 2n;
        assert.equal(raw, 2n);
        assert.throws(() => surgeryValue(shifted), /symmetrized/);
        return [
          ["Unit-shift shortcut", "hypothesis", "Perhaps any representative with Δ(1)=1 gives the same surgery value.", { uses: ["Surgery convention"] }],
          ["Unit-shift counterexample", "counterexample", `Multiplying the trefoil polynomial by t² preserves Δ(1)=1, but applying the derivative to that representative gives ${raw} instead of 1.`, { refutes: ["Unit-shift shortcut"], uses: ["Trefoil result"] }],
          ["Normalize before differentiating", "correction", "Fix symmetry as well as Δ(1)=1. Reject the shifted representative and differentiate the symmetrized polynomial.", { supersedes: ["Unit-shift shortcut"], based_on: ["Unit-shift counterexample"] }],
          ["Trefoil after normalization", "observation", `Reapplying the normalization checks and exact derivative gives ${surgeryValue(trefoil)}.`, { uses: ["Normalize before differentiating", "Trefoil result"] }],
        ];
      },
    },
    {
      author: "orientation-review",
      run() {
        assert.equal(surgeryValue(trefoil, -1n), -1n);
        assert.equal(surgeryValue(figureEight), -1n);
        assert.equal(surgeryValue(cinquefoil), 3n);
        return [
          ["Negative surgery", "observation", `Changing n from +1 to −1 gives trefoil value ${surgeryValue(trefoil, -1n)} under the stated formula.`, { uses: ["Trefoil after normalization", "Surgery convention"] }],
          ["Figure-eight comparison", "observation", `For the figure-eight polynomial, +1 surgery gives ${surgeryValue(figureEight)}.`, { uses: ["Polynomial inputs", "Normalize before differentiating"] }],
          ["Cinquefoil comparison", "observation", `For T(2,5), +1 surgery gives ${surgeryValue(cinquefoil)}.`, { uses: ["Polynomial inputs", "Normalize before differentiating"] }],
          ["Equal values across calculations", "finding", "The figure-eight +1 value equals the trefoil −1 value. The equality here concerns the computed invariant.", { compares: ["Figure-eight comparison", "Negative surgery"] }],
        ];
      },
    },
    {
      author: "connected-sum-review",
      run() {
        const sum = product(trefoil, figureEight);
        assert.equal(surgeryValue(sum), 0n);
        assert.equal(atOne(derivative(trefoil)), 0n);
        assert.equal(atOne(derivative(figureEight)), 0n);
        return [
          ["Connected-sum input", "assumption", "Use multiplicativity of the Alexander polynomial under connected sum.", { uses: ["Polynomial inputs"] }],
          ["Product calculation", "observation", `Multiplying the symmetric trefoil and figure-eight polynomials and differentiating gives ${surgeryValue(sum)} for +1 surgery on the connected sum.`, { uses: ["Connected-sum input", "Trefoil result", "Figure-eight comparison"] }],
          ["Product-rule cross-check", "verification", "Both first derivatives vanish at 1 and both polynomials evaluate to 1. The second derivative of the product therefore gives 1 + (−1) = 0 after dividing by two.", { checks: ["Product calculation"] }],
          ["Zero values in two controls", "finding", "The unknot and the product calculation both give zero. Preserve their distinct derivations when reporting that value.", { compares: ["Unknot control", "Product calculation"] }],
        ];
      },
    },
    {
      author: "arithmetic-review",
      run() {
        for (const polynomial of [unknot, trefoil, figureEight, cinquefoil, product(trefoil, figureEight)]) {
          // Symmetry pairs ±k, whose contributions to Δ''(1)/2 sum to a_k k².
          const symmetricSum = polynomial.filter(([power]) => power > 0)
            .reduce((sum, [power, coefficient]) => sum + coefficient * BigInt(power) ** 2n, 0n);
          assert.equal(symmetricSum, surgeryValue(polynomial));
        }
        return [
          ["Calculation with conventions", "proof_submitted", "The exact calculated +1 values are 0, 1, −1, and 3 for the unknot, trefoil, figure-eight, and T(2,5). The trefoil/figure-eight connected sum gives 0. These are conditional on the stated surgery formula and polynomial inputs.", { supports: ["Unknot control", "Trefoil after normalization", "Figure-eight comparison", "Cinquefoil comparison", "Product calculation"], uses: ["Surgery convention"] }],
          ["Independent coefficient check", "verification", "The coefficient sum over positive powers, Σ aₖ k², agrees with exact differentiation on all five inputs. The check covers arithmetic and the stated normalization.", { checks: ["Calculation with conventions"] }],
          ["Scope of conclusion", "limitation", "The calculation takes the polynomial identifications, the product rule for knot polynomials, and the surgery theorem as inputs. It supplies no topological proof of those inputs.", { qualifies: ["Calculation with conventions", "Independent coefficient check"] }],
          ["Next mathematical question", "question", "What additional invariant would distinguish the two calculations that both yield zero?", { based_on: ["Zero values in two controls"] }],
        ];
      },
    },
  ],
};
