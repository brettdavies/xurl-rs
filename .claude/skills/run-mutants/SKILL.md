---
name: run-mutants
description: >-
  Runs cargo-mutants over an area of xurl-rs and decides each missed mutant, by plan M's run procedure (KTD16) and
  decision rules (KTD17, KTD20, KTD22, KTD24). Use to run an area's batch (M7, M8, or a later area), a by-name rerun for
  a gap or cut PR, a -j1 rerun of timeouts, or a resume of a stopped batch, and to decide whether a missed mutant takes
  a test, an exclude_re entry, or a fix.
---

# Run mutants

Plan M, `docs/plans/2026-11-27-0033-test-mutation-testing-and-test-cuts-plan.md`, holds the reasons; this skill holds
the steps and the commands, each citing the KTD it follows. The scripts act on the checkout that holds them, from any
directory. Each answers `--help` with its usage and exit codes, and exits 2 naming a wrong argument. Below,
`M=.claude/skills/run-mutants/scripts`, run from the repository root.

Every run keeps these limits:

- cargo-mutants 27.1.0 only, since the plan's points rest on that version's source (KTD16 step 1). `preflight.sh` stops
  on any other and names the install command.
- One run at a time, on a machine where no `cargo`, `rustc`, or `cargo-nextest` runs. `preflight.sh` and `launch.sh`
  check that, and the run holds `~/dev/xurl-rs/.context/perf-measure.lock` (KTD16 step 2).
- A batch's processes share 32 GiB of memory and no swap, in a systemd user scope `launch.sh` starts it in, so a mutant
  that allocates without end runs out inside the batch. At the limit the kernel kills the scope's largest process alone
  and the batch goes on: a test killed that way shows `SIGKILL` in its mutant's log under `<run>/out/mutants.out/log/`
  and counts as failed. The first line of `<run>/cargo-mutants.log` names the scope, and `journalctl -k --grep <scope>`
  shows each kill in it.
- Nothing touches `~/.xurl`. § 1 keeps out each mutant whose tests would open the real token store, and `launch.sh`
  compares the directory's listing every 10 seconds and stops the run on any change. The canary sees writes only:
  KTD22's safety entries and the tests' offline default, a closed loopback port for a test that names no base URL, keep
  a read of the real store from reaching X. Run no development `xr` unless `XURL_TOKEN_STORE` names a scratch path, and
  send nothing to X.

## 1. Before an area's first batch, and sizing each batch (KTD22; KTD16 steps 6 and 9)

```bash
bash $M/default-scan.sh -- -f '<glob>'...
```

It names each of the area's mutants that replaces a body with `Default::default()` of a type whose `default()` reaches
the real store or X's production host: `Config`, whose `default()` is `Config::new()`, which reads the process
environment and not a test's overrides, and `EnvOverrides`, whose `default()` names no override. A client built on
either sends to `https://api.x.com` where a test pointed it at its mock server. Add another such type with `--type`.
Exit 1 names an `open` one. Give it a safety entry in `.cargo/mutants.toml`, under a comment that names it one (KTD22),
before the batch runs, unless reading shows it never reaches the store or X.

One `open` line on `config` is known and takes no entry: `Config::from_overrides` replaced with `Default::default()`.
Its `default()` calls `new()`, which calls `from_overrides`, the mutated function again, so it recurses until the stack
overflows before any request goes out. The list is read from the source, so it names mutants that cannot compile, and
cargo-mutants never runs those: each `Default::default()` mutant of a `TokenStore` function, since `TokenStore` has no
`Default`, and of `ClientBuilder::base_url` and `ClientBuilder::token_url`, since `ClientBuilder` has none. That is why
neither of those two drops the URL a test names.

Then read for the mutants the scan cannot see, and give each a safety entry: one whose tests write through a path the
mutated function returns, and one that drops or blanks an override of the real home directory, so a spawned `xr` falls
back to it. In the CLI those overrides are `XURL_TOKEN_STORE` (read in `env.rs`'s `from_process`, filtered in
`runner.rs`'s `run`), `HOME`, and the skill hosts' config- and base-directory variables (`skill_from_process`), which
`xr skill install` writes under. A `delete !` on the filter sends every spawned test to the real store. The scan does
list the two `Default::default()` mutants that blank every override: `from_process`, which sends every spawned test to
the real store, and `EnvOverrides::from_env`, which `from_process` takes the client variables from, and which sends
every spawned test to X. Each holds an entry already, so a scan that prints either one `open` has lost it.

A batch's estimate is its mutant count times the per-mutant wall time in the plan's § "Pilot measurements" (34.1 s at
`-j2`), and stays at most 6 hours; the CLI area splits into batches by file on one commit (M8), each naming its files
with `-f` and taking `--filler crates/xdk/src/testing/webhooks.rs --filler crates/xdk-consumer-check/src/main.rs`. Its
bound is 1.5 times the estimate, in seconds. Runs use `-j2`, the default.

## 2. Preflight (KTD16 steps 1 to 4)

```bash
run=$(bash $M/preflight.sh --area <area> -- -f '<glob>'...)
```

It checks a clean tree, an idle machine, 60 GB free plus 20 GB per job, cargo-mutants 27.1.0, and the workspace's own
target directory, then writes the run directory under `~/.cache/xurl-rs-mutants/` and prints its path. It adds the two
filler files (KTD16) to a filtered run; `--filler` replaces them, as a run that mutates no `xdk-rs` file needs
(`crates/xdk/src/testing/webhooks.rs`). It refuses filters that list no mutant outside the fillers.

On exit 75 a build is running. Wait in the background with a check every 10 seconds, at most 110 minutes per wait and 12
hours in all, then report:

```bash
timeout 6600 bash -c 'while pgrep -x "cargo|rustc|cargo-nextest" >/dev/null; do sleep 10; done'
```

## 3. Launch and watch (KTD16 steps 5 and 10)

```bash
bash $M/launch.sh "$run" --bound <seconds>
timeout -k 10 6600 bash $M/watch.sh "$run"   # in the background; start it again on 124
```

`launch.sh` checks that the memory-limited scope starts, the machine, and the lock, detaches the run under `setsid -f`,
and returns; start the watcher only on its exit 0. On 75 wait as in § 2 and launch the same `<run>` again. On 1 with
`launched before`, make a new run directory. On 1 naming the scope, nothing started and no batch runs without it: report
to the coordinating session that the user manager (`systemctl status user@$(id -u).service`) cannot start it, and launch
the same `<run>` once it can. On 1 naming the lock file, nothing started: launch the same `<run>` once `flock` can open
it. On 1 with `being launched by another call`, leave `<run>` to that call. The run records load, memory, and
build-directory sizes in `<run>/samples` and `<run>/sizes`, and reads the floor `preflight.sh` recorded. `watch.sh`
prints one line when the run ends. `quiet:` comes after 30 minutes with nothing written under `<run>/out` since the
launch: read the tail of the newest file in `<run>/out/mutants.out/log/`, then stop the run with
`kill -INT "$(cat "$run/pid")"` and watch it to its end. `died:` means the run ended with no exit code: read
`<run>/launch.log`, then clean up and resume, or, with `<run>/store-canary`, clean up and go to § 4.1.

## 4. Read the exit code (KTD16 step 7)

`watch.sh` prints the reading of `<run>/exit-code`. A `<run>/store-canary` file outranks the code: the run can end 0, 2,
3, 124, or 137 with the trip in it.

| Code                 | Meaning                                                  | Next                                                                             |
| -------------------- | -------------------------------------------------------- | -------------------------------------------------------------------------------- |
| any, `store-canary`  | The canary's directory changed under the run             | Cleanup, then stop and report; § 4.1                                             |
| 0, 2, 3              | All caught, some missed, some timed out                  | § 5 cleanup, then § 6                                                            |
| 4                    | The baseline failed in the copy                          | Cleanup; read `out/mutants.out/log/baseline.log` (KTD9's class); stop and report |
| 1, `disk-floor`      | Free space fell below the floor                          | Cleanup, free space, resume                                                      |
| 1, log `interrupted` | Stopped by `SIGINT` (a stall, or by hand)                | Cleanup, resume                                                                  |
| 1, otherwise         | A usage error, or the scope did not start                | Read `<run>/cargo-mutants.log`                                                   |
| 75                   | Another run took the lock first; nothing started         | A new run directory once the lock is free; never remove the lock                 |
| 124                  | The bound was reached                                    | Cleanup, resume, sized again by the per-mutant time in `outcomes.json`           |
| 137                  | cargo-mutants was killed 5 minutes after the bound       | Cleanup, resume                                                                  |
| 5, 6, 70, 125 to 127 | An `--in-diff` error, an internal error, or no `timeout` | Cleanup, then stop and report the log                                            |

### 4.1 The canary tripped

The mutant in flight, the one with a log in `out/mutants.out/log/` and no outcome, is the suspect, or the last to finish
when the trip came after the run ended. `<run>/store-canary` holds the listing that tripped it. Report to the
coordinating session before anything else: the store may need restoring. The batch does not resume with `seed.sh`: once
a safety entry (KTD22) keeps that mutant out, the batch starts again with `preflight.sh` on the commit that adds the
entry.

## 5. Clean up and resume (KTD16 steps 8 and 11)

After every run, whatever its code:

```bash
bash $M/cleanup.sh "$run"
```

It stops what cargo-mutants left running under `<run>/tmp`, empties and trashes the build directories, and keeps
`<run>/out`, which stays until every PR that reads it has merged. A test left running can write after the run ends, so
once nothing is left it compares the canary with its listing when the run began: a change writes `<run>/store-canary`
and exits 1, and § 4.1 applies, so `seed.sh` refuses that run. It signals by working directory, so it refuses a
`<run>` that is empty or outside `~/.cache/xurl-rs-mutants/`: with an empty `<run>`, its scan would signal every process
under `/tmp`.

A stopped batch resumes in a new run directory, on the same commit, with `HEAD` there and the tree clean:

```bash
next=$(bash $M/seed.sh "$run" "$run-resume")
bash $M/launch.sh "$next" --bound <seconds>
```

`seed.sh` copies the batch's settings and seeds every finished mutant but the fillers' as previously caught, and
`launch.sh` adds `--iterate`. Never run `--iterate` on the same `--output`. The matrix reads both run directories.
`seed.sh` refuses a resume whose list is not the batch's remainder, as with a `--shard k/n` batch, whose slice moves
once `--iterate` drops the finished mutants: it writes the remainder to `<next>.names`, which runs by name (§ 8).

## 6. Read the run (KTD18)

```bash
scripts/mutants-matrix.py --out ~/.cache/xurl-rs-mutants/matrix-<area>-<short sha> \
  [--keep <file>] [--accepted <file>] [--tip <commit>] <run>...
```

Exit 1 is a self-check line: do what a `file-content`, `baseline-partial`, or `caught-without-killer` line names, and
stop and report any other. Exit 2 names a wrong input. The lists live in `~/.cache/xurl-rs-mutants/lists/`.

A run on a branch that a squash merge removed from `dev`'s history is an ancestor of no `dev` commit after that merge,
so a set of runs that mixes one with a run on `dev` from after the merge has no newest commit and fails `file-content`
on every file. Give `--tip <commit>`, the base the cut starts from, with a run at it: that run is the newest of each
file it mutated, and every other file still has to hold its content at the tip (KTD18, KTD20). The newest run of a file
stands for the whole file, so a by-name run at a commit other than the one its file's whole-file run is at replaces that
file's records with its own few: give whole-file runs, and a by-name run only at the commit of the batch it completes,
as step 5's resume is.

Report the per-mutant time beside the load in `<run>/samples`, and say so when the load was above 16 (KTD16 step 2).
Rerun each timeout alone at `-j1` (§ 8, KTD24): one that passes there means `-j2` slowed the suite past the bound, and
`timeout_multiplier` goes into `.cargo/mutants.toml`. The pilot's list-4 mutants were all caught again at `-j1`, so
later areas skip that check (the plan's § "Pilot measurements").

## 7. Decide each missed mutant (M5's approach)

1. **Doctests (KTD17).** List the doctests that run, the opening fences with no info string or `rust`:

   ```bash
   rg -n --no-heading '^\s*(//[/!] ?)?```' crates/*/src crates/xdk/README.md \
     | awk -F: '$1 != f { f = $1; n = 0 } ++n % 2' | grep -E '```(rust)?$'
   ```

   For each missed mutant in a function one of them reaches, apply its diff in a scratch clone at the run's commit and
   run `cargo test --doc -p <package>`. Apply a diff with `patch -p0 < <diff>` from the clone's root, never
   `git apply`; `outcomes.json` gives each mutant's `diff_path`. A doctest that fails catches the mutant: record it as
   caught, with no gap test. An area no running doctest reaches says so in its gap PR.
2. **Read the function and choose:**
   - **A test** that asserts the behavior the mutant breaks, through `xdk`'s public API (`crates/xdk/tests`, or a unit
     test of a `pub` item the integration path cannot reach); through `xr` for a behavior only `xr` shows.
   - **An `exclude_re` entry** (KTD22) when the mutant changes nothing a caller can observe, or every difference it
     makes needs timing or a socket state no deterministic test sets up, a file-system failure the test's file system
     cannot produce, a crash before the disk syncs, the real home directory, or code behind a `cfg` the host never
     compiles. Each case's conditions are in KTD22. The entry names the file and function without a line number,
     `'crates/xdk/src/<file>\.rs:[0-9]+:[0-9]+: replace <function> '`, narrower for one mutant, under a TOML comment
     giving the reason.
   - **The accepted list** for a struct-field mutant that changes no behavior, since `exclude_re` never reaches one
     (KTD10): a line of file, function, field, and reason, tab-separated, in `lists/`, quoted in the gap PR body.
   - **A `fix` PR** when the mutant shows the code is wrong: its own `fix(...)` PR with a changelog entry, and the
     area's runs wait for it (KTD26).
3. **Red first (AE6).** Apply the mutant's diff in a scratch clone with `patch -p0`, run the new test, and quote the
   failure in the PR body.
4. **Rerun the missed mutants by name on the branch** (§ 8). Each ends caught, excluded, or accepted.

## 8. Rerun by name (KTD20, KTD24)

Put the names in a file, one per line as `--list` prints them, from `list1-missed.txt`, `timeouts.txt`, or a cut's
catches. This prints every name a list holds; keep the section you mean:

```bash
sed -nE 's/^ *(crates\/[^ ]+\.rs:[0-9]+:[0-9]+: .*)/\1/p' <list>
```

Then:

```bash
run=$(bash $M/preflight.sh --area <area>-rerun [--jobs 1] --names <file>)
bash $M/launch.sh "$run" --bound <seconds>
# watch, read the code, clean up: §§ 3 to 5
bash $M/check-names.sh "$run" [<resume>...]
```

`preflight.sh` adds `-f` for each named file and an escaped `-F '^<name>$'` for each name, with the fillers, and refuses
a name `--list` does not print: refresh that file first (KTD20). `check-names.sh` prints each name's outcome and exits 1
when one has none, so the rerun does not count. Judge only the named mutants: a struct-field mutant of a named file
comes along and is held to its recorded outcome, and the fillers are not judged.

In a cut PR (M9), every named mutant ends caught, except that one of the area's timeouts may time out again. One that
ends missed means a deleted test was needed: restore a test that caught it, rerun that mutant, and record it on the
card.
