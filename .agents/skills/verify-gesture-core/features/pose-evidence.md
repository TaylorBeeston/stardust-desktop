# Pose evidence

A consumer evaluates one validated hand sample and gets every named pose's gates in physical units with provenance; unknown values stay unknown and several poses may be active together.

## Sub-features

- `missing-not-zero`: unpublished native metric and missing joints are `Unknown`, never 0.
- `no-context`: palm-up without a gravity vector is `Unknown(NoContext)`.
- `provenance`: geometric, native and context-dependent features carry distinct origins.
- `nonexclusive`: palm_up and open_hand can both pass; membership is heuristic, not probability.
- `real-static-sanity`: real static captures separate pinch from open palm by gap.

## How to get to it (user POV)

- `PoseModel::new(&profile).evaluate(&sample)` or `PoseModel::feature(&sample, Feature::…)`.

## Driving it with core-verify.sh

Preconditions:

- Launch build done.

- **Missing vs zero.** Run `core-verify.sh missing_is_not_zero_and_not_release`. `ok`.
- **No context.** Run `core-verify.sh up_vector_unknown_makes_palm_up_unknown_not_false`. `ok`.
- **Provenance.** Run `core-verify.sh provenance_distinguishes_native_geometry_and_context`. `ok`.
- **Non-exclusive.** Run `core-verify.sh poses_are_nonexclusive_and_open_hand_does_not_imply_pinch_neutral`. `ok`.
- **Real static frames.** Run `core-verify.sh real_static_fixture_gap_sanity`. `ok`.
- **Codec keeps missingness.** Run `core-verify.sh codec_preserves_missing_versus_zero`. `ok`.

## Gotchas

- `real_static_fixture_gap_sanity` reads `crates/palm-reach/tests/fixtures/hand_poses`; removing that crate breaks it.
- Membership values are display heuristics; never compare them as probabilities.
