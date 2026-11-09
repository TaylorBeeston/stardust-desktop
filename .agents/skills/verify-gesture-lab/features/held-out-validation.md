# Held-out validation

Fit uses only confirmed Fit-partition takes; validation replays whole, untouched SealedValidation takes with the exact engine and the current draft, and refuses to pass without enough positives and negative exposure.

## Sub-features

- `fit-candidate` proposes pinch enter/exit with explanation (worst positive, closest negative, clearance).
- `fit-insufficient` / `fit-conflict` / `fit-unobservable` report instead of inventing thresholds.
- `validate-pass` needs ≥2 held-out pinches all recalled, ≥1 negative with ≥1.5 s valid time, 0 false activations, 0 duplicates.
- `validate-viewed` excludes held-out takes already viewed when validating a different candidate ("no longer untouched").
- `validate-fail-retire` moves viewed held-out takes to Development after a failure.
- `validate-source` excludes takes whose source fingerprint (incl. `declared_source`) is unsupported for the current source.
- `validate-scope`: each gesture whose parameters differ from HEAD is validated on its own held-out takes (see palm-up-fitting.md); changed parameters no recipe covers block the pass.

## How to get to it (user POV)

- Record held-out takes with the `Rec held-out …` buttons, then press `Fit`, then `Validate`.

## Driving it with lab-harness.sh

Preconditions:

- Confirmed takes: 2 fit pinches, 1 fit near-miss, 2 held-out pinches, 1 held-out near-miss.

- **Fit.** Run `lab-harness.sh press "Fit"`. `LAB_EVENT fit` outcome `candidate`, changed enter 25.0→19.4 mm, exit 35.0→29.4 mm (with the scripted data). Panel shows the three explanation lines.
- **Validate.** Run `lab-harness.sh press "Validate"`. `LAB_EVENT validate` verdict `passed`; panel `VALIDATION PASSED held-out pinches 2/2 | false 0 in 3.0s negatives`.
- **Viewed takes refused.** After changing the draft (e.g. `turn "Pinch enter" -90`), run `lab-harness.sh press "Validate"`. Verdict `insufficient_evidence`; report `excluded` lists each earlier held-out take as `already viewed when validating candidate …`. Record fresh held-out takes, `Confirm labels`, `Validate` again → `passed`.
- **Proof.** `final-data/reports/validation-*.json` has per-take results, exclusions, manifest hash, notes (pilot gates; scope; Poisson bound).

## Gotchas

- Insufficient held-out negatives give `INSUFFICIENT`, not a pass.
- The failure → retire → fresh-takes path is not in the journey; it is proven by `cargo test -p gesture-lab failed_validation_retires_viewed_takes_and_requires_fresh_ones`.
- Scripted SYNTHETIC takes make this pass deterministically; it says nothing about human reliability.
- Prompt/ghost conditions other than no-cue are excluded from validation by design.
