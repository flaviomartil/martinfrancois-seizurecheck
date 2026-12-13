# CHANGELOG

## [unreleased]

### Fixed

- **feat: --to after the end of the file checks to the end instead of giving no verdict** (run.rs:163-167)
  - Made the "no verdict" gate condition explicit: only gives no verdict when `range.from() >= end` (i.e., `--from` at or after the file end)
  - When `--from` is before the end but `--to` is past the end, the range checks to the file end and gives a verdict
  - This aligns with ADR 0395 and the design from PR #720
