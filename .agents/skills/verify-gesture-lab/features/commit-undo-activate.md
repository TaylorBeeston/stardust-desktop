# Commit, undo, reload and activate

Only a validated draft can be committed; each commit is an immutable revision with parent and evidence hashes, undo appends a restore revision, and activation is a separate, explicit, machine-wide step: it writes the shared ACTIVE record that every stardust-gestures consumer (the lab preview included) hot-reloads, cancelling and waiting for a valid neutral.

## Sub-features

- `commit-validated` writes `revisions/000001.json` and moves `HEAD` (CAS).
- `commit-refused` refuses when the draft changed since validation.
- `undo-restore` appends a `restore` revision with the parent's values.
- `reload` rebuilds the head profile from disk with a matching definition hash.
- `activate` writes the shared `ACTIVE`; every consumer reloads (epoch +1) and awaits neutral.

## How to get to it (user POV)

- Press `Commit` after a passing `Validate`; press `Undo`; press `Activate (all apps)`.
- Inspect with `gesture-lab inspect`.

## Driving it with lab-harness.sh

Preconditions:

- A passing validation of the current draft (see held-out-validation).

- **Commit.** Run `lab-harness.sh press "Commit"`. `LAB_EVENT commit {"revision":1,"parent":null}`; panel `committed revision 1 … NOT active until you press Activate`. `lab inspect` → `head: 1`, `active: null`.
- **Refused commit.** Run `lab-harness.sh turn "Pinch enter" -90` then `lab-harness.sh press "Commit"`. No new commit event; message `draft changed since validation; validate again`.
- **Second revision.** Record fresh held-out takes (see held-out-validation), then `lab-harness.sh press "Validate"` and `lab-harness.sh press "Commit"`. `revision 2, parent 1`, enter larger than rev 1.
- **Undo.** Run `lab-harness.sh press "Undo"`. `LAB_EVENT undo {"revision":3,"kind":{"kind":"restore","restored_from":1}}`; rev 3 definition hash equals rev 1.
- **Activate.** Run `lab-harness.sh press "Activate (all apps)"`. `LAB_EVENT activate {"revision":3,…}`, then `LAB_EVENT profile_status` with `revision 3` from the lab's add-on recognizer; the demo client logs `DEMO_EVENT profile {"revision":3}`; `lab-harness.sh lab inspect` → `active.revision: 3`.
- **Rearm under the activated profile.** Run `lab-harness.sh hands play rest` then `hands play pinch`. `LAB_EVENT preview_gesture` `completed` with `epoch 2`, `profile_revision 3`.
- **Reload.** Run `lab-harness.sh restart-lab`, then `hands play rest` and `hands play pinch`. The new log's `session_open` has `head 3`, `active 3`, `draft_hash` = rev 3 `definition_hash`; `profile_status` reports revision 3 with `engine_hash` = rev 3; a `preview_gesture completed` with revision 3 follows.
- **Proof.** `inspect-after-commit.json` vs `inspect-final.json`, `lab-session-1.log` vs final log, `final-data/profiles/local-user/{revisions,HEAD,ACTIVE,draft.json}`.

## Gotchas

- Activation during a held pinch (no Started until release) is proven by `cargo test -p gesture-lab activation_during_a_held_pinch_does_not_fire_until_fresh_release`, not by the journey.
- Undo after a restore goes to the restored revision's parent; with no parent it reports `nothing to undo`.
- Activation is machine-wide for every stardust-gestures consumer reading the same profile dir.
