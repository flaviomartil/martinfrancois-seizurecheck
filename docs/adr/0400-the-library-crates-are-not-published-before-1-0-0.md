---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The library crates are not published before 1.0.0

## Context and Problem Statement

[Issue 464](https://github.com/martinfrancois/seizurecheck/issues/464) asked whether
`seizurecheck-core`, `seizurecheck-decode` and `seizurecheck-report` should be crates someone
outside this repository can depend on. The workspace sets `publish = false` in
`[workspace.package]` of `Cargo.toml`, and no record says what a library caller may rely on.
The code points both ways. [ADR 0148](0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md)
removed `#[non_exhaustive]` from ten enums of the core on purpose, so each new variant is a
breaking change for an outside user. Most report types have public fields, and no manifest has
`rust-version`, `readme`, `keywords` or `categories`. `seizurecheck-decode` builds only where
`FFMPEG_DIR` points at the pinned FFmpeg build, which `cargo xtask fetch-ffmpeg` unpacks and
`.cargo/config.toml` sets, and neither reaches a caller who depends on the crate from a registry.
Three public types do not implement `Debug`, and the core's crate root makes ten modules public,
among them steps of the analysis such as `conversion` and `photometry`.

The command, its JSON report with a generated schema and the analysis versions per standard are
already a documented contract for outside users. The library crates add a second possible
contract, one that costs API work now and semver care on every later change. Should the library
crates be something people outside this repository can depend on?

## Decision Drivers

* Nobody outside this repository has asked to depend on the crates.
* The command, the JSON schema and the analysis versions already give an outside user a stable
  contract, whatever the internal crates do.
* The design may still change freely until the maintainer declares 1.0.0, as
  [ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md) says.
* A published crate promises an API, and every later change to it is weighed for semver.
* The crates exist for the command and for later front ends in this repository.

## Considered Options

* No, internal for now
* Yes, publish `seizurecheck-core` and `seizurecheck-report` with the first release, not `seizurecheck-decode`
* Yes, all three

## Decision Outcome

Chosen option: "No, internal for now", because no outside caller has asked for the crates, and
the command, the JSON schema and the analysis versions are already the stable contract. The
library crates have no stability promise and exist for the command and later front ends in this
repository. `publish = false` stays in `[workspace.package]` until 1.0.0.
[ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md) already says the library may break
until then, so this record adds no new exception. ADR 0148 stays as it is.

### Consequences

* Good, because the analysis can be reshaped without a semver question until 1.0.0.
* Good, because `seizurecheck-decode` needs no way of its own to find the pinned FFmpeg build.
* Bad, because a front end outside this repository cannot depend on the analysis yet, and the
  binary stays the only complete example of a caller.

### Confirmation

`Cargo.toml` keeps `publish = false` in `[workspace.package]`, and its comment names this record.
`docs/README.md` links this record under "The program". `cargo xtask check-adr` and `ci/run`
pass.

## Pros and Cons of the Options

### No, internal for now

Keep `publish = false` and record that the library crates have no stability promise.

* Good, because it costs one record and changes no code.
* Good, because the existing contract through the command and the JSON report stays the one an
  outside user relies on.
* Bad, because an outside front end cannot reuse the analysis until a later decision publishes it.

### Yes, publish `seizurecheck-core` and `seizurecheck-report` with the first release, not `seizurecheck-decode`

Settle the API first: `#[non_exhaustive]` that keeps the command's build-time check, private
fields with constructors on the report model, a smaller public module list for the core,
documentation examples, `Debug` on every public type, `rust-version` and the registry metadata.

* Good, because an outside front end could reuse the analysis and the report.
* Bad, because it is about a week of API work, and every later change to those crates is weighed
  for semver.
* Bad, because the rename and the shape of the API would have to settle before the first release.

### Yes, all three

As the option above, plus a way for `seizurecheck-decode` to find or fetch the pinned FFmpeg build
from a build script.

* Good, because every part of the analysis would be reusable.
* Bad, because fetching a native dependency from a build script is a supply-chain decision of its
  own, on top of the API work.

## More Information

The decision was made in a comment on
[issue 464](https://github.com/martinfrancois/seizurecheck/issues/464) on 2026-12-07: the library
crates keep `publish = false` until 1.0.0. The README needs no change, because it no longer calls
the crates a reusable library. The record should be looked at again when a front end needs the
analysis, as
[ADR 0013](0013-command-line-program-with-a-library.md) says one may be added later on top of the
same library.
