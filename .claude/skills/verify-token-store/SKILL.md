---
name: verify-token-store
description: >-
  Model-checks the xurl token store with TLA+: the OAuth2 refresh, the move of ~/.xurl into ~/.xurl/auth.yml, and the
  headless sign-in. Use after any change to, move of, or rename in crates/xdk/src/store/, the refresh or headless
  sign-in functions in crates/xdk/src/auth/, crates/xurl-cli/src/cli/runner.rs, the step hints in
  crates/xurl-cli/src/cli/hints.rs, or crates/xurl-cli/src/cli/commands/auth/signin.rs.
---

# Verify the token store

Three TLA+ specs check every order of steps, within their bounds, for the places where processes share the token store.
A change there can break a rule that every test passes.

**Sync commit:** `a091ab1cf8fc242be58038bf42718a6cd0f79835`, the commit at which the specs were last confirmed to
describe the code.

| Folder              | What it models                                                                       |
| ------------------- | ------------------------------------------------------------------------------------ |
| `store-writers/`    | One OAuth2 refresh while other processes sign in, clear, remove, and refresh         |
| `layout-move/`      | The move of `~/.xurl` into `~/.xurl/auth.yml`, with writers and refreshers across it |
| `headless-sign-in/` | `xr auth oauth2 --no-browser`, steps 1 and 2, across that move                       |

Each folder holds the spec, `view.mjs` (the chart's plain words), and `cfg/`: one config per setting of the code,
`chart.cfg` (small enough to draw), and `variant-*.cfg` (a broken copy of the code that one rule must catch).

Change only these verification files during a run, never product code. Never weaken a rule, narrow a config, or shrink a
bound to get a pass. Run no development `xr` unless `XURL_TOKEN_STORE` names a scratch path, and send nothing to X.

## 1. Does the change concern the specs

From the repository root:

```bash
git diff --stat a091ab1cf8fc242be58038bf42718a6cd0f79835 -- \
  crates/xdk/src/auth crates/xdk/src/store crates/xurl-cli/src/cli/runner.rs \
  crates/xurl-cli/src/cli/hints.rs crates/xurl-cli/src/cli/commands/auth/signin.rs
```

The diff reads the working tree, so uncommitted changes count.

- **No output, exit status 0:** report all three models as `in sync, no covered file changed since a091ab1` and stop.
  The command reads product code only, so after an edit to a spec or config here, run sections 5 and 7 for that model
  whatever it prints.
- **A git error,** as in a clone without that commit: `blocked`.
- **Output:** read each changed hunk, name the function it changes, and find that function in the coverage record. Every
  model and action naming it needs checking. A function that moved, split, or was renamed is still covered. So is new
  code that writes, reads, locks, or moves the store or the pending flow, or picks a sign-in step: add it to the record,
  and its file to this command when no listed path holds it.

**Rerunning an unchanged spec proves nothing about the change.** A spec describes the code it was written from, so it
passes whatever the code does now. Compare each changed function with its actions first. Where the code changed shape (a
check moved or removed, a step split or merged, a lock taken or dropped, a new branch or writer), edit the spec so one
action is again one indivisible step of the code, re-pin the action comment's lines, relabel the step in `view.mjs`
where its words no longer say what the code does, and then rerun that model. A change to comments, formatting, or a path
no action follows alters nothing.

## 2. Coverage record

Paths are under `crates/xdk/src/` unless they start with `cli/`, which is `crates/xurl-cli/src/cli/`. Line numbers live
only in the specs' action comments.

### store-writers

| Code                                                                                                                                              | Actions                              |
| ------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| `auth/oauth2.rs`: `refresh_oauth2_token`                                                                                                          | `P1` to `P7`                         |
| `auth/oauth2.rs`: `refresh_grant`                                                                                                                 | `P4*`, `H1FindsExpired`              |
| `auth/token_endpoint.rs`: `post`, `answer`                                                                                                        | `P4*`, `H1FindsExpired`, `Q1SignsIn` |
| `auth/oauth2.rs`: `stored_oauth2_user`; `store/tokens.rs`: `first_oauth2_user_for_app`                                                            | `P3Rereads`                          |
| `auth/oauth2.rs`: `exchange_code_for_token`; `store/tokens.rs`: `put_answered_oauth2_token`                                                       | `Q1SignsIn`                          |
| `auth/credentials.rs`: `refresh_oauth2`                                                                                                           | `H1FindsExpired`, `H2HookSaves`      |
| `store/hook.rs`: `on_token_rotated`, `on_token_refreshed`, `hook_app`, `refresh_target_user`                                                      | `H2HookSaves`                        |
| `store/tokens.rs`: `put_refreshed_oauth2_token`, `write_oauth2_token`, `MintedFrom::destination`; `store/account_names.rs`: `share_account_names` | `P5`, `P7`, `H2`                     |
| `store/mod.rs`: `update`, `update_at`, `refuse_if_app_missing`, `active_app_or_create`                                                            | `P5`, `P7`, `H2`                     |
| `store/mod.rs`: `refuse_unless_writable`, `refuse_if_load_failed`                                                                                 | `P2`, `P3`, `E1`                     |
| `store/mod.rs`: `load_backing_file`                                                                                                               | `P3`, `Q4DeletesFile`                |
| `store/tokens.rs`: `clear_oauth2_token_for_app`, `clear_all_for_app`                                                                              | `Q2Clears`, `Q4ClearsApp`            |
| `store/mod.rs`: `remove_app`, `set_default_user`, `set_default_app`                                                                               | `Q3`, `Q6`, `Q7`                     |
| `store/lock.rs`: `RefreshLock`                                                                                                                    | `P2`, `RefreshLockHolds`             |

| Rule                    | Holds when                                                                                          | Code it rests on                                                                                           |
| ----------------------- | --------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `SingleSpend`           | No refresh token goes out in two grants, apart from one whose new pair never reached the store (A1) | `refresh_oauth2_token`, `RefreshLock`, `exchange_code_for_token`, `refresh_oauth2`, `token_endpoint::post` |
| `LandsWhereRead`        | A rotated pair and a `/2/users/me` answer land only on the login they came from                     | `refresh_oauth2_token`, `put_refreshed_oauth2_token`, `MintedFrom::destination`, `on_token_rotated`        |
| `PeerWriteStands`       | What another process signed in, cleared, removed, or emptied during a grant stays                   | `update`, `update_at`, `write_oauth2_token`, `MintedFrom::destination`, `remove_app`, `clear_all_for_app`  |
| `NoGrantWithoutKeep`    | No grant goes out while the store cannot keep the pair                                              | `refresh_oauth2_token`, `refuse_unless_writable`, `refresh_oauth2`                                         |
| `RotatedPairSavedFirst` | No other request goes out between X's answer and the save                                           | `refresh_oauth2_token`                                                                                     |
| `LiveAfterRefresh`      | A refresh that returns success leaves a refresh token X accepts, for that login                     | `refresh_oauth2_token`, `put_refreshed_oauth2_token`, `on_token_rotated`                                   |

### layout-move

| Code                                                                              | Actions                                      |
| --------------------------------------------------------------------------------- | -------------------------------------------- |
| `cli/runner.rs`: the `adopt_directory_layout` call                                | When `M` runs                                |
| `store/layout.rs`: `adopt_directory_layout`                                       | `M1`, `MTakes`, `M9` to `M11`                |
| `store/layout.rs`: `finish_interrupted_move`                                      | `MChecksStranded`, `M3`, `M4MakesDir`, `M5`  |
| `store/layout.rs`: `move_into_directory`                                          | `StartsMove`, `M6` to `M9`                   |
| `store/layout.rs`: `keep_as_backup`, `move_sidecars`, `remove_lock_files`         | `M3`, `M5`, `M6`, `M10`                      |
| `store/layout.rs`: `create_store_dir`, `ensure_store_dir`                         | `M4`, `M7`, `W2`, `RefreshStarts`            |
| `store/layout.rs`: `locate_store`, `path_to_open`, `moved_to`                     | `Locates`, `MovedFrom`                       |
| `store/mod.rs`: `update`, `load_backing_file`, `refuse_if_load_failed`            | `W2`, `W3`, `RefreshSaves`                   |
| `store/lock.rs`: `StoreLock`, `RefreshLock`                                       | `MTakes`, `W3Reads`, `RefreshRereads`        |
| `store/atomic.rs`: `write_atomically`                                             | `W3Saves`                                    |
| `auth/oauth2.rs`: `refresh_oauth2_token`; `store/tokens.rs`: `write_oauth2_token` | `RefreshStarts` to `RefreshSaves`            |
| `auth/oauth2.rs`: `refresh_grant`; `auth/token_endpoint.rs`: `post`, `answer`     | `GrantAnswered`, `GrantLost`, `GrantRefused` |

| Rule                 | Holds when                                                                                | Code it rests on                                                           |
| -------------------- | ----------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `NoLostWrite`        | Every write a caller saw succeed, and the first content, is in the store opened next      | `adopt_directory_layout`, `move_into_directory`, `moved_to`, `update`      |
| `StrandedKept`       | A file holding a store is never removed or overwritten; once retired it is kept as `.bak` | `finish_interrupted_move`, `move_into_directory`, `keep_as_backup`         |
| `OneWriterAtATime`   | Two processes never read, change, and write one store file at once                        | `adopt_directory_layout`, `finish_interrupted_move`, `StoreLock`, `update` |
| `OneStoreAfterCrash` | After a crash mid-move, the next run leaves one store                                     | `adopt_directory_layout`, `finish_interrupted_move`, `path_to_open`        |
| `SingleSpend`        | As in store-writers, across the move                                                      | `refresh_oauth2_token`, `RefreshLock`, the move's refresh locks            |
| `LiveAfterRefresh`   | As in store-writers, across the move                                                      | `refresh_oauth2_token`, `write_oauth2_token`, `write_atomically`           |
| `KeptUntilSaved`     | While a grant is out, the file the refresh read stays at its path and can take the answer | `adopt_directory_layout`, `finish_interrupted_move`, `move_into_directory` |

A change that drops the refresh's re-read under the refresh lock (`refresh_oauth2_token`) is confirmed in
`store-writers`. `layout-move` holds no view a refresh read before the lock, so by design it reports `blocked` for such
a change: give that reason in its result line, take the `store-writers` result as the verdict, and do not escalate the
`blocked` as a failure.

### headless-sign-in

| Code                                                                                                                                                         | Actions                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------- |
| `cli/runner.rs`: `adopt_directory_layout`; `auth/mod.rs`: `client_app`                                                                                       | `S1Locates`, `S2Locates`                  |
| `cli/commands/auth/signin.rs`: the headless steps and their pending path                                                                                     | `S1*`, `S2*`                              |
| `auth/oauth2.rs`: `run_remote_step1`, `check_remote_step1`, `refuse_unless_store_keeps`                                                                      | `S1Checks`, `S1Saves`                     |
| `auth/pending.rs`: `save`; `store/layout.rs`: `ensure_store_dir`; `store/atomic.rs`: `write_atomically`                                                      | `S1Saves`                                 |
| `auth/pending.rs`: `load`                                                                                                                                    | `S2Loads`, `S2DeletesExpired`             |
| `auth/oauth2.rs`: `run_remote_step2`, `check_flow`, `redirect_code`                                                                                          | `S2Checks`                                |
| `auth/oauth2.rs`: `exchange_code_for_token`                                                                                                                  | `S2Sends` to `S2Deletes`                  |
| `auth/token_endpoint.rs`: `post`, `answer`                                                                                                                   | `S2Sends`                                 |
| `store/tokens.rs`: `put_oauth2_token`, `put_answered_oauth2_token`; `store/account_names.rs`: `share_account_names`                                          | `S2Saves`                                 |
| `store/mod.rs`: `promote_to_default_if_first_credentialed`, `default_app_is_uninitialized`, `default_lacks_credentials`; `store/types.rs`: `App::has_tokens` | `S2Promotes`                              |
| `auth/pending.rs`: `delete`                                                                                                                                  | `S2Deletes`                               |
| `store/layout.rs`: the move, `carry_pending`, `locate_store`, `moved_to`                                                                                     | `M*`, `XrCarriesLeftover`, `FreshPending` |
| `store/mod.rs`: `refuse_unless_writable`, `refuse_if_load_failed`                                                                                            | `Keeps`                                   |
| `cli/hints.rs`: `sign_in_again_hint`, `redirect_url_again_hint`, `pending_app_hint`; `store/snapshot.rs`                                                     | The `hint` an `S2` refusal sets           |
| `cli/runner.rs`: the order hints are tried in                                                                                                                | The same                                  |

| Rule                 | Holds when                                                                     | Code it rests on                                                                 |
| -------------------- | ------------------------------------------------------------------------------ | -------------------------------------------------------------------------------- |
| `SavedUnderStep1App` | Step 2 stores the login under the app step 1 started the flow for              | `run_remote_step1`, `run_remote_step2`, `check_flow`, `client_app`               |
| `CodeOnlyWhenKept`   | Step 2 sends the single-use code only when the store can keep the tokens       | `exchange_code_for_token`, `refuse_unless_store_keeps`, the move's refresh locks |
| `RefusalRestarts`    | After any refusal, the step `xr` hands out succeeds when X answers             | `check_flow`, `redirect_code`, `load`, the three hint functions                  |
| `FlowSurvivesMove`   | The last live flow step 1 saved is the one a new step 2 reads, across the move | `save`, `load`, `carry_pending`, `move_sidecars`, `check_remote_step1`           |
| `OwnFlowDeleted`     | A diagnostic, not a promise: step 2 deletes only the flow it read              | `load`, `delete`                                                                 |

## 3. Breaks the code leaves open

A code config records each rule it expects to break as a `\* breaks: <Rule> (<ID>)` line; every other rule it lists must
hold. A `variant` ID marks a broken variant.

| ID              | Rules and configs                                                  | What happens                                                                                                                                                                                                                                                                        |
| --------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `A2`            | `SingleSpend`, `store-nolock-*`                                    | A filesystem without `flock` lets two refreshes send one token                                                                                                                                                                                                                      |
| `P8`            | `SingleSpend`, `NoGrantWithoutKeep`, `rotated-*`                   | An in-code `OAuth2Credential` refreshes with no lock and no re-read, so an `xr` refresh of the same login can send its token too, and its grant can go out while the store takes no write. Open by decision                                                                         |
| `F3`            | `FlowSurvivesMove`, `one`, `emb`, `emb-oneFlow`                    | Step 1 saves the flow beside the path its run located, after a move took the store from it: an `xr` whose own move failed, or an embedder that located the store mid-move. Step 1 does not read the store again, so the window runs from locating to saving. Step 2 misses the flow |
| `two-hops`      | `RefusalRestarts`, `one`, `emb`                                    | Step 1 is run again while a step 2 for the earlier flow runs and is refused. The step handed out, that step 2 again, is refused for its state, and that refusal hands out step 1, which succeeds                                                                                    |
| `shared-client` | `SavedUnderStep1App`, `shared`                                     | Apps sharing a client id pass `check_flow`, so `--app B` on A's flow stores under B                                                                                                                                                                                                 |
| `diagnostic`    | `OwnFlowDeleted`, `one`, `one-nomkdir`, `emb`, `twoApps`, `shared` | `load` removes an expired file in a step of its own, and `delete` removes whatever the path holds, so either can remove a newer flow                                                                                                                                                |

The specs' assumptions: A1, X retires a refresh token at the grant, with no grace period. A2, a lock is as strong as the
filesystem's `flock`. A3, X refuses a code sent twice. A4, every writer takes the store's sidecar lock (Go `xurl` and
hand edits do not). A5, a dead process's locks are released and each file is as its last completed rename left it. A6,
Ctrl-C kills an ordinary command.

Outside all three, so a pass says nothing about them: time and timeouts; scopes and token contents; OAuth1 and bearer
credentials; migrations that run when the store opens; the browser sign-in; file modes, owners, and links; Windows lock
semantics; dry runs; two embedders on one in-code credential; an in-memory view after a failed or reentrant update; a
sign-in with no `--app` on a store with no default app; `CLIENT_ID` overriding an app's stored one; and an `xr` 4.3.0 or
earlier as a writer. Bounds: two registered apps, two logins and the unnamed one, and at most two peer writes
(`store-writers`); three runs of the move, two writes, and one write by an outside client (`layout-move`); two runs of
each step, one crash, and one failed `mkdir` (`headless-sign-in`). The finish of an interrupted move never fails to make
its directory. A verdict is per rule, so a second way to break a rule that a config already records as broken goes
unseen. Under the code's guards no `layout-move` run reaches the move's first rename with a stranded file, so dropping
`keep_as_backup` there breaks no rule: judge a change to it by reading it. `StrandedKept` is seen failing on
`variant-noMoveLock`, and `RefusalRestarts` on `variant-noClientCheck`.

## 4. Prerequisites

Each failure here makes the outcome `blocked` for every model.

1. Java 11 or later: `java -version`.
2. The pinned TLC, `tla2tools.jar` v1.7.4, in a cache folder outside the repository. Section 5's command checks its
   sha256 before any run and stops on a mismatch: delete the file and fetch it once more.

   ```bash
   cache="${XDG_CACHE_HOME:-$HOME/.cache}/verify-token-store"
   mkdir -p "$cache"
   test -f "$cache/tla2tools.jar" || curl -fsSL -o "$cache/tla2tools.jar" \
     https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
   ```

3. pstack, for `/statechart`. Claude Code reads a pstack skill by file, as pstack's `docs/harness/claude-code.md` maps
   it, since the `Skill` tool refuses it. With no copy at hand, take the `pstack` folder of
   <https://github.com/cursor/plugins>.

## 5. Rerun

One run per rule per config, each rule as that run's only `INVARIANT`: TLC stops at the first rule a run breaks, so one
run over all of a config's rules would leave the rest unchecked. All three models:

```bash
bash <<'SH'
export JAR="${XDG_CACHE_HOME:-$HOME/.cache}/verify-token-store/tla2tools.jar"
export SKILL="$(git rev-parse --show-toplevel)/.claude/skills/verify-token-store"
export OUT="$(mktemp -d)"
echo "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88  $JAR" | sha256sum -c --quiet || exit 2
check_one() {
  src="$SKILL/$1/cfg/$2.cfg" dir="$OUT/$1/$2/$3"
  mkdir -p "$dir" && cp "$SKILL/$1"/*.tla "$dir/" || return
  { sed '/^INVARIANTS/,$d' "$src"; printf 'INVARIANT %s\n' "$3"; } > "$dir/run.cfg"
  spec=$(cd "$dir" && echo *.tla)
  (cd "$dir" && timeout -k 10 900 java -Xmx1g -XX:+UseParallelGC -Djava.io.tmpdir="$dir" \
    -cp "$JAR" tlc2.TLC -workers 1 -fp 0 -metadir "$dir/meta" -config run.cfg "${spec%.tla}" > tlc.out 2>&1)
  rc=$?
  case $rc in 0) got=holds ;; 12) got=breaks ;; *) got="exit-$rc" ;; esac
  want=holds; grep -q "^\\\\\* breaks: $3 " "$src" && want=breaks
  echo "$1 $2 $3 $want $got $dir/tlc.out"
}
export -f check_one
for model in ${@:-store-writers layout-move headless-sign-in}; do
  [ -d "$SKILL/$model/cfg" ] || { echo "no configs under $SKILL/$model/cfg" >&2; exit 2; }
  for src in "$SKILL/$model"/cfg/*.cfg; do
    cfg=$(basename "$src" .cfg)
    rules=$(sed '1,/^INVARIANTS/d' "$src" | tr -d ' ')
    [ -n "$rules" ] || { echo "$src lists no rule under INVARIANTS" >&2; exit 2; }
    for named in $(sed -n 's/^\\\* breaks: \([A-Za-z0-9_]*\) .*/\1/p' "$src"); do
      grep -qx "$named" <<<"$rules" || { echo "$src records a break of $named and does not check it" >&2; exit 2; }
    done
    for rule in $rules; do echo "$model $cfg $rule"; done
  done
done > "$OUT/list.txt"
[ -s "$OUT/list.txt" ] || { echo "nothing to run" >&2; exit 2; }
xargs -P "$(getconf _NPROCESSORS_ONLN)" -n 3 bash -c 'check_one "$@"' _ < "$OUT/list.txt" | sort > "$OUT/results.txt"
[ "$(wc -l < "$OUT/results.txt")" -eq "$(wc -l < "$OUT/list.txt")" ] || { echo "a run reported nothing: $OUT" >&2; exit 2; }
awk '$4 != $5 { print "DIFFER", $0; bad++ } { runs[$1]++; if ($4 == $5) same[$1]++ }
     END { for (m in runs) print m ": " same[m] + 0 " of " runs[m] " runs match"; exit bad > 0 }' "$OUT/results.txt"
status=$?
echo "results: $OUT/results.txt"
exit $status
SH
```

For one model or two, name them: `bash -s -- layout-move <<'SH'`. A `DIFFER` line reads model, config, rule, recorded
verdict, TLC's verdict, and TLC's output. Exit 0: every verdict matches. Exit 1: at least one differs. Exit 2: nothing
was judged.

At the sync commit all 174 runs match, in 31 to 36 s on 16 cores (Linux, Java 21).

## 6. Read every result with `/statechart`

Use pstack's `/statechart` skill, as its own file describes, on each config whose verdict differs or whose break you
report: it shows each broken rule as its shortest path. For a model that passes, draw its `chart.cfg`. Give it the
model's `view.mjs`, keep its output outside the repository, and hand it the pinned jar, since it does not check which
TLC it runs (its scripts name the setting for a jar).

- A report listing **Rules not checked** leaves those rules unproven: `blocked`, never a pass.
- An output folder it refuses as already used: give it a new one.
- A non-zero exit: read `report.md`. A broken rule exits non-zero too.

## 7. Judge a difference

- **A rule breaks that its config says holds.** Replay the counterexample against the real code, one step per action, as
  a scratch test or a live repro with a local server in place of X. A step the code cannot take means the spec is wrong:
  fix it and say what was wrong. Every step happening means a bug: name the commit, tell the steps in the code's words
  and the harm, and keep the repro out of the product tree. A step that needs a pause the code gives no way to make is
  unconfirmed: `blocked`.
- **A rule holds that its config says breaks.** On a code config, confirm that a change to the code closed that path,
  then remove the `breaks:` line and its row in section 3. On a `variant-*.cfg` the line stays: the spec no longer lets
  that rule fail, so fix the spec until it does, or report `blocked`.
- **After any spec or config edit**, rerun that model's variants. Each must still break its rule: a check that cannot
  fail proves nothing. A new safeguard in the code gets its own variant.
- **An `exit-N` verdict** is TLC or Java failing (`exit-150`: the spec does not parse; `exit-11`: a state with no step,
  so the spec lacks an end action; `exit-124`: the run timed out): `blocked`, with that output as the trace.

Move the sync commit everywhere this file names it, with section 5's run count and time, only after all three specs
describe the code at the new commit and their line pins match it.

## 8. Result

End with one line per model, `<model>: <outcome>, <reason>`:

- **in sync:** no change alters what the spec describes, and every verdict that was run matches.
- **updated:** the code changed shape, the spec describes it, every verdict matches its config, and each variant breaks
  its rule.
- **bug:** the spec describes the code, and a replayed counterexample happens in it. A model can be updated and bug.
- **blocked:** the check could not run or could not be brought in line. Say exactly why.
