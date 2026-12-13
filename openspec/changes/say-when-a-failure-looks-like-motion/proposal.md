## Why

Issue 396 asks for a note under each failure that says whether it looks like camera motion, from
attempt 6 of issue 37, without changing the verdict. Harmless motion can fail a rule set, and the
reader now has to judge it from still frames alone.

## What Changes

* The balanced-transitions note of a luminance flash failure gains a motion share: the share of
  the failing area whose change a shift of the frame before explains, over content that does not
  repeat within five steps along it.
* The note names the reading `motion-over-non-repeating-content` in the summary, the JSON and
  the HTML report.
* The motion step runs only on failing frames, in the analysis bands.
* No verdict, failure, area or count changes.
