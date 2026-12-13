---
status: accepted
date: 2026-12-12
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# A failure says what share of it looks like motion over non-repeating content

## Context and Problem Statement

Harmless motion can fail a rule set, because seizurecheck counts motion as flashing
([ADR 0140](0140-motion-stays-in-the-flash-count.md), [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)).
A reader then judges each such failure from the still frames of the HTML report. Attempt 6 of
issue 37 could tell, per tile and frame, whether the change is explained by motion over content
that does not repeat within about five steps along it. It lets every harmless clip of the
reference set pass but misses a blurred laser grid under two rule sets, so it may not decide a
verdict. [Issue 396](https://github.com/martinfrancois/seizurecheck/issues/396) asks for it as a
note. Where does the note go, what does it say, and what does it cost?

## Decision Drivers

* No verdict, failure, area or count changes ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* A passing analysis pays nothing: the step runs only on the failing spans.
* The step must run on the analysis threads, not on one thread as attempt 6 did.
* The note names its reading, so a reader can look it up.
* The same numbers on every platform and every number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).

## Considered Options

* A new top-level `motion` field on each failure
* The motion share beside the balanced transitions
* A new interpretation with its own listing

## Decision Outcome

Chosen option: "The motion share beside the balanced transitions", because that note already runs
only on failures for luminance flashes, already goes to the summary, the JSON and the HTML report,
and already carries the words that tell a reader what the numbers mean. The JSON report's
`balanced_transitions` gains a `motion` object with the transitions it found, their share and the
reading `motion-over-non-repeating-content`, or null when it found none. The HTML report and the
summary add the share and the reading to the sentence they already print.

The measurement reads the luminance of the frames the detection kept, in the bands of 16 rows.
Each tile of a quarter of a box compares a small set of shifts with the frame before, keeps the
best one, and samples the picture five steps along and against it. A tile that repeats explains
nothing. A transition of the flash area counts when its tile does not repeat and the shifted
frame matches it within a quarter of the critical difference.

The note names no interpretation of the rule set and does not rest on one: the reading is
informational and no lenient reading is evaluated for it. No analysis version rises, because no
verdict can change.

### Consequences

* Good, because every harmless clip's motion failure can carry a number a reader checks.
* Good, because a passing analysis and a still picture cost nothing.
* Bad, because the share sits under `balanced_transitions`, whose name speaks of balance.
* Bad, because the repeat test cannot tell a blurred laser grid from non-repeating content, so
  the note can be silent or low on a real hazard.
* Neutral, because the pinned example reports and the smoke digest change while the verdict part
  of the digest stays.

### Confirmation

* `cargo test -p seizurecheck-core --test flash balanced_transitions` keeps every pinned balance
  number, with the motion path running beside it.
* `cargo test -p seizurecheck-report --test json` and `--test html` check the report form.
* The motion path reads only frames of a failure, and the bands combine in their order, so the
  numbers do not depend on the thread count.
