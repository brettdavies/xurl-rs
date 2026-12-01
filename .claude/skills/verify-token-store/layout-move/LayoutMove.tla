----------------------------- MODULE LayoutMove -----------------------------
(***************************************************************************)
(* The move of a single-file store at ~/.xurl into ~/.xurl/auth.yml, with  *)
(* a refresher across it.                                                  *)
(*                                                                         *)
(* M is adopt_directory_layout as each xr process runs it before it opens  *)
(* the store (crates/xurl-cli/src/cli/runner.rs:443): a first run and      *)
(* later runs, each after a crash or not. W is one handle that located the *)
(* store once and keeps that path: an embedder's TokenStore, an older xr,  *)
(* or an xr whose own move failed (LongLivedHandle); with                  *)
(* LongLivedHandle = FALSE it is an xr process that starts after a run of  *)
(* M has finished. W writes through locked updates and refreshes the       *)
(* login. R is an xr process that starts after a run of M and refreshes    *)
(* the same login through the path it locates. O (OutsideWriter) is a     *)
(* client that never runs the move, such as Go xurl 1.3.0+ or a library    *)
(* client given ~/.xurl/auth.yml: it writes a store there once, while the  *)
(* file is missing and no run of M is going.                               *)
(*                                                                         *)
(* Paths: "x0" is ~/.xurl, "mg" ~/.xurl.migrating, "bk"                     *)
(* ~/.xurl.migrating.bak, "ay" ~/.xurl/auth.yml. A store file holds the    *)
(* writes it carries (0 is what the store held before the move) and the    *)
(* login's refresh token (0: no login; 1: the expired token it started     *)
(* with). Lock sidecars are inodes: removing one and opening the path      *)
(* again gives a new inode, while a process that opened the old one keeps  *)
(* it (Unix only).                                                         *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
    LongLivedHandle,  \* TRUE: W may locate the store before or during a move
    WithR,            \* R runs
    WRefreshes,       \* W refreshes the login once
    MaxRuns,          \* runs of adopt_directory_layout, the first included
    MaxWrites,        \* W's writes
    MkdirFails,       \* TRUE: creating ~/.xurl/ can fail with nothing in its place
    Guards,           \* the code's safeguards: a subset of {"refuseMovedPath", "lockAsidePaths"};
                      \* a broken variant drops one
    OutsideWriter,    \* O writes ~/.xurl/auth.yml once
    Variant           \* "code", or a broken variant that drops one lock or step

Procs == {"W", "R"}
Paths == {"x0", "mg", "ay"}
LockPaths == {"x0", "x0r", "mg", "mgr", "ay", "ayr"}
NoFile == [ex |-> FALSE, w |-> {}, rt |-> 0]
Fresh  == [ex |-> TRUE, w |-> {}, rt |-> 0]
Start  == [ex |-> TRUE, w |-> {0}, rt |-> 1]

VARIABLES
    x0,        \* what sits at ~/.xurl: "file", "dir", or "none"
    fx0,       \* the file at ~/.xurl
    mg, bk, ay,
    lk,        \* lock path -> the inode it names now (0: missing)
    nextIno,
    live, nextTok,
    \* M
    mpc, runs, mOpen, mHas, crashPending,
    \* W and R
    pc,        \* Procs -> phase
    path,      \* Procs -> the path it located
    sl,        \* Procs -> the store-lock inode it opened (W's split update)
    rl,        \* Procs -> the refresh-lock inode it opened
    holds,     \* Procs -> inodes it holds
    base,      \* W: the store its update read
    writes,    \* W: updates made
    refreshed, \* Procs -> whether it has run its refresh
    spent, pair,
    \* History
    acked,     \* W's writes it saw succeed
    sent, dbl, orphaned,
    overlap,   \* a file was written while W's read-modify-write of it was open
    badEnd     \* a run after a crash ended with the store split

vars == <<x0, fx0, mg, bk, ay, lk, nextIno, live, nextTok,
          mpc, runs, mOpen, mHas, crashPending,
          pc, path, sl, rl, holds, base, writes, refreshed, spent, pair,
          acked, sent, dbl, orphaned, overlap, badEnd>>

Files == <<x0, fx0, mg, bk, ay>>
MVars == <<mpc, runs, mOpen, mHas, crashPending>>
PVars == <<pc, path, sl, rl, holds, base, writes, refreshed, spent, pair>>
Hist == <<acked, sent, dbl, orphaned, overlap, badEnd>>

Init ==
    /\ x0 = "file"
    /\ fx0 = Start
    /\ mg = NoFile
    /\ bk = NoFile
    /\ ay = NoFile
    /\ lk = [p \in LockPaths |-> 0]
    /\ nextIno = 1
    /\ live = {1}
    /\ nextTok = 2
    /\ mpc = "idle"
    /\ runs = 0
    /\ mOpen = [p \in LockPaths |-> 0]
    /\ mHas = {}
    /\ crashPending = FALSE
    /\ pc = [p \in Procs |-> "init"]
    /\ path = [p \in Procs |-> "none"]
    /\ sl = [p \in Procs |-> 0]
    /\ rl = [p \in Procs |-> 0]
    /\ holds = [p \in Procs |-> {}]
    /\ base = NoFile
    /\ writes = 0
    /\ refreshed = [p \in Procs |-> FALSE]
    /\ spent = [p \in Procs |-> 0]
    /\ pair = [p \in Procs |-> 0]
    /\ acked = {}
    /\ sent = {}
    /\ dbl = FALSE
    /\ orphaned = {}
    /\ overlap = FALSE
    /\ badEnd = FALSE

----------------------------------------------------------------------------
(* Helpers.                                                                *)

\* locate_store and path_to_open (layout.rs:77-82, :173-183).
LocateNow == IF x0 = "file" THEN "x0"
             ELSE IF ~ay.ex /\ mg.ex THEN "mg"
             ELSE "ay"

\* The store the next call opens.
Current == CASE x0 = "file"        -> fx0
             [] ~ay.ex /\ mg.ex    -> mg
             [] OTHER              -> ay

\* A read of p fails: p is a directory, or its directory is a file.
Blocked(p) == (p = "x0" /\ x0 = "dir") \/ (p = "ay" /\ x0 = "file")

\* refuseMovedPath (layout::moved_to, layout.rs:190-211, read by
\* load_backing_file, mod.rs:242-268): a missing file at p that a move took
\* away loads as unreadable, so the update is refused: ~/.xurl while a
\* stranded file sits aside, or ~/.xurl.migrating once ~/.xurl is a file
\* again or auth.yml exists. A path that is simply missing stays a fresh
\* store.
MovedFrom(p) ==
    /\ "refuseMovedPath" \in Guards
    /\ \/ p = "x0" /\ x0 = "none" /\ mg.ex
       \/ p = "mg" /\ ~mg.ex /\ (x0 = "file" \/ ay.ex)

Refused(p) == Blocked(p) \/ MovedFrom(p)

\* The file a read of p finds when it is not blocked.
Read(p) == CASE p = "x0" /\ x0 = "file"  -> fx0
             [] p = "x0"                 -> NoFile
             [] p = "mg"                 -> mg
             [] OTHER                    -> ay

MHolds == mHas

FreeFor(me, i) ==
    /\ i \notin UNION {holds[q] : q \in Procs \ {me}}
    /\ (me = "M" \/ i \notin MHolds)

\* The inode a process gets when it opens the sidecar at lp, creating it when
\* it is missing.
OpenIno(lp) == IF lk[lp] = 0 THEN nextIno ELSE lk[lp]
OpenLk(lp) == IF lk[lp] = 0 THEN [lk EXCEPT ![lp] = nextIno] ELSE lk
OpenNext(lp) == IF lk[lp] = 0 THEN nextIno + 1 ELSE nextIno

\* Whether W's open read-modify-write is of a file a step now writes.
WOpenOn(ps) == pc["W"] = "inRMW" /\ path["W"] \in ps

\* The writes of every file that holds a store.
AllWrites == fx0.w \cup mg.w \cup bk.w \cup ay.w

RLock(p) == IF p = "x0" THEN "x0r" ELSE IF p = "mg" THEN "mgr" ELSE "ayr"

----------------------------------------------------------------------------
(* M: adopt_directory_layout (layout.rs:107-155).                           *)

EndRun ==
    /\ mpc' = "idle"
    /\ mHas' = {}
    /\ crashPending' = FALSE

\* The store a call opens when the files are as given.
StoreOf(x02, fx02, mg2, ay2) == CASE x02 = "file"       -> fx02
                                  [] ~ay2.ex /\ mg2.ex -> mg2
                                  [] OTHER              -> ay2

\* The run's verdict on the files the step leaves: after a crash, one store,
\* holding what the store held before the move.
EndCheck(x02, fx02, mg2, ay2) ==
    badEnd' = (badEnd \/ (crashPending /\ (\/ mg2.ex /\ x02 # "file"
                                           \/ 0 \notin StoreOf(x02, fx02, mg2, ay2).w)))

\* M opens the sidecar at lp and waits for it in phase ph.
MOpens(lp, ph) ==
    /\ mOpen' = [mOpen EXCEPT ![lp] = OpenIno(lp)]
    /\ lk' = OpenLk(lp)
    /\ nextIno' = OpenNext(lp)
    /\ mpc' = ph

\* Each phase M waits in: the sidecar it waits for, the one it opens next
\* ("" for none), and the phase after. Under lockAsidePaths the refresh lock
\* comes before the store lock of the same path, as a refresh takes them.
Waits == [waitR0    |-> <<"x0r", "x0", "waitL0">>,
          waitL0    |-> <<"x0", "", "locked">>,
          finWaitR  |-> <<"mgr", "mg", "finWait">>,
          finWait   |-> <<"mg", "", "finHeld">>,
          moveWaitR |-> <<"mgr", "mg", "moveWait">>,
          moveWait  |-> <<"mg", "", "moving">>]

\* M1: a single-file store at ~/.xurl or a stranded ~/.xurl.migrating, and
\* the first lock opened (layout.rs:111-127).
M1Starts ==
    /\ mpc = "idle"
    /\ runs < MaxRuns
    /\ runs' = runs + 1
    /\ IF x0 # "file" /\ ~mg.ex
       THEN /\ EndRun /\ EndCheck(x0, fx0, mg, ay)
            /\ UNCHANGED <<lk, nextIno, mOpen>>
       ELSE IF Variant = "noMoveLock"
       THEN /\ mpc' = "locked"
            /\ UNCHANGED <<lk, nextIno, mOpen, mHas, crashPending, badEnd>>
       ELSE /\ IF "lockAsidePaths" \in Guards /\ Variant # "noDirRefreshLock"
               THEN MOpens("x0r", "waitR0")
               ELSE MOpens("x0", "waitL0")
            /\ UNCHANGED <<mHas, crashPending, badEnd>>
    /\ UNCHANGED <<Files, live, nextTok, PVars, acked, sent, dbl, orphaned, overlap>>

\* M2: the lock M waits for taken, once the inode it opened is free
\* (lock.rs:57-85, :140-165), and the next one opened.
MTakes ==
    /\ mpc \in DOMAIN Waits
    /\ LET w == Waits[mpc]
       IN /\ FreeFor("M", mOpen[w[1]])
          /\ mHas' = mHas \cup {mOpen[w[1]]}
          /\ IF w[2] = ""
             THEN /\ mpc' = w[3]
                  /\ UNCHANGED <<mOpen, lk, nextIno>>
             ELSE MOpens(w[2], w[3])
    /\ UNCHANGED <<Files, live, nextTok, runs, crashPending, PVars, Hist>>

\* Whether the finish keeps a stranded file as .bak under that file's locks.
LocksBackup == "lockAsidePaths" \in Guards /\ Variant # "noFinishBackupLock"

\* move_into_directory takes the aside path's locks first and holds them
\* across its renames (layout.rs:317-320).
StartsMove ==
    CASE "lockAsidePaths" \notin Guards \/ Variant = "noAsideLock" ->
             /\ mpc' = "moving"
             /\ UNCHANGED <<lk, nextIno, mOpen>>
      [] Variant = "noAsideRefreshLock" -> MOpens("mg", "moveWait")
      [] OTHER -> MOpens("mgr", "moveWaitR")

\* finish_interrupted_move (layout.rs:265-302), then the check that ends the
\* run when ~/.xurl is no file (:129-131).
MChecksStranded ==
    /\ mpc = "locked"
    /\ IF mg.ex /\ x0 # "file" /\ Variant # "noFinish"
       THEN IF x0 = "dir" /\ ay.ex /\ ~LocksBackup
            \* The stranded file kept as .bak with none of its locks.
            THEN /\ bk' = mg
                 /\ mg' = NoFile
                 /\ overlap' = (overlap \/ WOpenOn({"mg"}))
                 /\ EndRun /\ EndCheck(x0, fx0, NoFile, ay)
                 /\ UNCHANGED <<x0, fx0, ay, lk, nextIno, mOpen>>
            \* The stranded file's locks, taken before the finish reads or
            \* changes anything (:269-279).
            ELSE /\ IF Variant = "noFinishWait"
                    THEN /\ mpc' = "finHeld"
                         /\ UNCHANGED <<lk, nextIno, mOpen>>
                    ELSE IF "lockAsidePaths" \in Guards /\ Variant # "noFinishRefreshLock"
                    THEN MOpens("mgr", "finWaitR")
                    ELSE MOpens("mg", "finWait")
                 /\ UNCHANGED <<Files, mHas, crashPending, badEnd, overlap>>
       ELSE IF x0 = "file"
       THEN /\ StartsMove
            /\ UNCHANGED <<Files, mHas, crashPending, badEnd, overlap>>
       ELSE /\ EndRun /\ EndCheck(x0, fx0, mg, ay)
            /\ UNCHANGED <<Files, lk, nextIno, mOpen, overlap>>
    /\ UNCHANGED <<live, nextTok, runs, PVars, acked, sent, dbl, orphaned>>

\* M3: beside a store already in its directory, the stranded file is kept as
\* .bak (keep_as_backup, :280-283, :342-354).
M3KeepsBackup ==
    /\ mpc = "finHeld"
    /\ x0 = "dir" /\ ay.ex
    /\ bk' = mg
    /\ mg' = NoFile
    /\ overlap' = (overlap \/ WOpenOn({"mg"}))
    /\ EndRun /\ EndCheck(x0, fx0, NoFile, ay)
    /\ UNCHANGED <<x0, fx0, ay, lk, nextIno, live, nextTok, runs, mOpen, PVars,
                   acked, sent, dbl, orphaned>>

\* O: a store written at ~/.xurl/auth.yml, and ~/.xurl/ made for it, by a
\* client that never runs the move.
OWritesStore ==
    /\ OutsideWriter
    /\ mpc = "idle"
    /\ ~ay.ex
    /\ x0 # "file"
    /\ x0' = "dir"
    /\ ay' = Fresh
    /\ UNCHANGED <<fx0, mg, bk, lk, nextIno, live, nextTok, MVars, PVars, Hist>>

\* M4: otherwise ~/.xurl/ is created for the stranded file (:284-286). A
\* file at ~/.xurl refuses it: the finish returns, releasing the stranded
\* file's locks, and the run goes on to move that file (:129-132). Creating
\* the directory fails no other way here.
M4MakesDir ==
    /\ mpc = "finHeld"
    /\ ~(x0 = "dir" /\ ay.ex)
    /\ IF x0 = "file"
       THEN /\ mHas' = mHas \ {mOpen["mg"], mOpen["mgr"]}
            /\ StartsMove
            /\ UNCHANGED x0
       ELSE /\ x0' = "dir"
            /\ mpc' = "finMade"
            /\ UNCHANGED <<mHas, lk, nextIno, mOpen>>
    /\ UNCHANGED <<fx0, mg, bk, ay, live, nextTok, runs, crashPending, PVars, Hist>>

\* M5: the stranded file renamed to auth.yml, its locks released, and both
\* layouts' lock files removed (:287-293, move_sidecars :359-362).
M5FinishesMove ==
    /\ mpc = "finMade"
    /\ ay' = mg
    /\ mg' = NoFile
    /\ lk' = [lk EXCEPT !["x0"] = 0, !["x0r"] = 0, !["mg"] = 0, !["mgr"] = 0]
    /\ overlap' = (overlap \/ WOpenOn({"mg", "ay"}))
    /\ EndRun /\ EndCheck(x0, fx0, NoFile, mg)
    /\ UNCHANGED <<x0, fx0, bk, nextIno, live, nextTok, runs, mOpen, PVars,
                   acked, sent, dbl, orphaned>>

\* M6: an older stranded file kept as .bak, then ~/.xurl renamed aside
\* (move_into_directory, :321-326).
M6RenamesAside ==
    /\ mpc = "moving"
    /\ bk' = IF mg.ex THEN mg ELSE bk
    /\ mg' = fx0
    /\ fx0' = NoFile
    /\ x0' = "none"
    /\ mpc' = "aside"
    /\ overlap' = (overlap \/ WOpenOn({"x0", "mg"}))
    /\ UNCHANGED <<ay, lk, nextIno, live, nextTok, runs, mOpen, mHas, crashPending,
                   PVars, acked, sent, dbl, orphaned, badEnd>>

\* M7: ~/.xurl/ created (:327, create_store_dir :433-442).
M7MakesDir ==
    /\ mpc = "aside"
    /\ x0 # "file"
    /\ x0' = "dir"
    /\ mpc' = "dirMade"
    /\ UNCHANGED <<fx0, mg, bk, ay, lk, nextIno, live, nextTok, runs, mOpen, mHas,
                   crashPending, PVars, Hist>>

\* M9: a file took the directory's place, or (MkdirFails) the directory
\* cannot be made, so the store is put back over whatever sits at ~/.xurl
\* and the run returns ~/.xurl (:327-330, :144-152).
M9PutsBack ==
    /\ mpc = "aside"
    /\ x0 = "file" \/ (MkdirFails /\ x0 = "none")
    /\ x0' = "file"
    /\ fx0' = mg
    /\ mg' = NoFile
    /\ overlap' = (overlap \/ WOpenOn({"x0", "mg"}))
    /\ EndRun /\ EndCheck("file", mg, NoFile, ay)
    /\ UNCHANGED <<bk, ay, lk, nextIno, live, nextTok, runs, mOpen, PVars,
                   acked, sent, dbl, orphaned>>

\* M8: ~/.xurl.migrating renamed to ~/.xurl/auth.yml, and
\* move_into_directory returns, releasing the aside path's locks (:331-336).
M8RenamesInto ==
    /\ mpc = "dirMade"
    /\ ay' = mg
    /\ mg' = NoFile
    /\ mpc' = "into"
    /\ mHas' = mHas \ {mOpen["mg"], mOpen["mgr"]}
    /\ overlap' = (overlap \/ WOpenOn({"mg", "ay"}))
    /\ UNCHANGED <<x0, fx0, bk, lk, nextIno, live, nextTok, runs, mOpen,
                   crashPending, PVars, acked, sent, dbl, orphaned, badEnd>>

\* M10: ~/.xurl.lock and ~/.xurl.refresh.lock removed while M still holds
\* them (:134, move_sidecars :359-362), and under lockAsidePaths the aside
\* path's lock files M made (:135).
M10RemovesLocks ==
    /\ mpc = "into"
    /\ lk' = IF "lockAsidePaths" \in Guards
             THEN [lk EXCEPT !["x0"] = 0, !["x0r"] = 0, !["mg"] = 0, !["mgr"] = 0]
             ELSE [lk EXCEPT !["x0"] = 0, !["x0r"] = 0]
    /\ mpc' = "sidecars"
    /\ UNCHANGED <<Files, nextIno, live, nextTok, runs, mOpen, mHas, crashPending,
                   PVars, Hist>>

\* M11: every lock M holds released as adopt_directory_layout returns
\* (:145, :155).
M11Releases ==
    /\ mpc = "sidecars"
    /\ EndRun /\ EndCheck(x0, fx0, mg, ay)
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, runs, mOpen, PVars,
                   acked, sent, dbl, orphaned, overlap>>

\* M dies at any point; its locks are released (A5).
MCrash ==
    /\ mpc # "idle"
    /\ mpc' = "idle"
    /\ mHas' = {}
    \* Only a crash between the renames strands the store.
    /\ crashPending' = (crashPending \/ mpc \in {"aside", "dirMade"})
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, runs, mOpen, PVars, Hist>>
----------------------------------------------------------------------------
(* W and R.                                                                *)

\* An xr process opens the store once its own run of M has moved it; one
\* whose run put ~/.xurl back is W under LongLivedHandle.
Started(p) ==
    IF p = "W" /\ LongLivedHandle THEN TRUE
    ELSE runs >= 1 /\ mpc = "idle" /\ ~crashPending /\ LocateNow = "ay"

\* W1, R's start: the store located once (layout.rs:77-82).
Locates(p) ==
    /\ pc[p] = "init"
    /\ Started(p)
    /\ (p = "R" => WithR)
    /\ pc' = [pc EXCEPT ![p] = "ready"]
    /\ path' = [path EXCEPT ![p] = LocateNow]
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, MVars, sl, rl, holds, base, writes,
                   refreshed, spent, pair, Hist>>

W1Locates == Locates("W")
R0Locates == Locates("R")

\* W2: the sidecar beside W's path opened, created when missing; the store's
\* directory created first for auth.yml (mod.rs:763-765, lock.rs:57-85).
W2OpensLock ==
    /\ pc["W"] = "ready"
    /\ writes < MaxWrites
    /\ IF path["W"] = "ay" /\ x0 = "file"
       THEN /\ writes' = writes + 1
            /\ UNCHANGED <<x0, lk, nextIno, pc, sl>>
       ELSE /\ x0' = IF path["W"] = "ay" /\ x0 = "none" THEN "dir" ELSE x0
            /\ sl' = [sl EXCEPT !["W"] = OpenIno(path["W"])]
            /\ lk' = OpenLk(path["W"])
            /\ nextIno' = OpenNext(path["W"])
            /\ pc' = [pc EXCEPT !["W"] = "slOpened"]
            /\ UNCHANGED writes
    /\ UNCHANGED <<fx0, mg, bk, ay, live, nextTok, MVars, path, rl, holds, base, refreshed,
                   spent, pair, Hist>>

\* W3: the lock taken once the inode W opened is free, and the store re-read:
\* a directory is refused; a missing file is a fresh store (mod.rs:242-268).
W3Reads ==
    /\ pc["W"] = "slOpened"
    /\ FreeFor("W", sl["W"])
    /\ LET f == Read(path["W"])
       IN IF Refused(path["W"])
          THEN /\ pc' = [pc EXCEPT !["W"] = "ready"]
               /\ writes' = writes + 1
               /\ UNCHANGED <<holds, base>>
          ELSE /\ pc' = [pc EXCEPT !["W"] = "inRMW"]
               /\ holds' = [holds EXCEPT !["W"] = @ \cup {sl["W"]}]
               /\ base' = IF f.ex THEN f ELSE Fresh
               /\ UNCHANGED writes
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, MVars, path, sl, rl, refreshed, spent, pair, Hist>>

\* W3: the write saved by rename over W's path, and the lock released
\* (write_atomically, atomic.rs:214-234). A rename over a directory fails.
W3Saves ==
    /\ pc["W"] = "inRMW"
    /\ LET p == path["W"]
           c == [base EXCEPT !.w = @ \cup {writes + 1}]
           ok == CASE p = "x0" -> x0 # "dir"
                   [] p = "mg" -> TRUE
                   [] p = "ay" -> x0 = "dir"
       IN /\ x0' = IF ok /\ p = "x0" THEN "file" ELSE x0
          /\ fx0' = IF ok /\ p = "x0" THEN c ELSE fx0
          /\ mg' = IF ok /\ p = "mg" THEN c ELSE mg
          /\ ay' = IF ok /\ p = "ay" THEN c ELSE ay
          /\ acked' = IF ok THEN acked \cup {writes + 1} ELSE acked
    /\ writes' = writes + 1
    /\ pc' = [pc EXCEPT !["W"] = "ready"]
    /\ holds' = [holds EXCEPT !["W"] = @ \ {sl["W"]}]
    /\ UNCHANGED <<bk, lk, nextIno, live, nextTok, MVars, path, sl, rl, base, refreshed, spent, pair,
                   sent, dbl, orphaned, overlap, badEnd>>

\* W4, R1: the refresh lock beside the path taken, the store re-read under
\* it (oauth2.rs:780-795). A directory or a missing login is refused; a
\* login another process refreshed is used as it is.
RefreshStarts(p) ==
    /\ pc[p] = "ready"
    /\ ~refreshed[p]
    /\ (p = "W" => WRefreshes)
    /\ (p = "W" => writes = MaxWrites)
    /\ IF path[p] = "ay" /\ x0 = "file"
       THEN /\ pc' = [pc EXCEPT ![p] = "failed"]
            /\ refreshed' = [refreshed EXCEPT ![p] = TRUE]
            /\ UNCHANGED <<x0, lk, nextIno, rl>>
       ELSE /\ x0' = IF path[p] = "ay" /\ x0 = "none" THEN "dir" ELSE x0
            /\ rl' = [rl EXCEPT ![p] = OpenIno(RLock(path[p]))]
            /\ lk' = OpenLk(RLock(path[p]))
            /\ nextIno' = OpenNext(RLock(path[p]))
            /\ pc' = [pc EXCEPT ![p] = "rlOpened"]
            /\ refreshed' = [refreshed EXCEPT ![p] = TRUE]
    /\ UNCHANGED <<fx0, mg, bk, ay, live, nextTok, MVars, path, sl, holds, base, writes, spent, pair, Hist>>

RefreshRereads(p) ==
    /\ pc[p] = "rlOpened"
    /\ (Variant = "noRefreshLock" \/ FreeFor(p, rl[p]))
    /\ LET f == Read(path[p])
       IN CASE Blocked(path[p]) \/ ~f.ex \/ f.rt = 0 ->
                 /\ pc' = [pc EXCEPT ![p] = "failed"]
                 /\ UNCHANGED <<holds, spent>>
            [] f.rt # 1 ->
                 /\ pc' = [pc EXCEPT ![p] = "ok"]
                 /\ UNCHANGED <<holds, spent>>
            [] OTHER ->
                 /\ pc' = [pc EXCEPT ![p] = "granting"]
                 /\ holds' = [holds EXCEPT ![p] = @ \cup {rl[p]}]
                 /\ spent' = [spent EXCEPT ![p] = f.rt]
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, MVars, path, sl, rl, base, writes, refreshed, pair, Hist>>

\* The grant; X retires the token and mints one (A1).
GrantAnswered(p) ==
    /\ pc[p] = "granting"
    /\ spent[p] \in live
    /\ live' = (live \ {spent[p]}) \cup {nextTok}
    /\ pair' = [pair EXCEPT ![p] = nextTok]
    /\ nextTok' = nextTok + 1
    /\ pc' = [pc EXCEPT ![p] = "rotated"]
    /\ sent' = sent \cup {spent[p]}
    /\ dbl' = (dbl \/ (spent[p] \in sent /\ spent[p] \notin orphaned))
    /\ UNCHANGED <<Files, lk, nextIno, MVars, path, sl, rl, holds, base, writes, refreshed, spent,
                   acked, orphaned, overlap, badEnd>>

GrantLost(p) ==
    /\ pc[p] = "granting"
    /\ spent[p] \in live
    /\ live' = (live \ {spent[p]}) \cup {nextTok}
    /\ nextTok' = nextTok + 1
    /\ pc' = [pc EXCEPT ![p] = "failed"]
    /\ holds' = [holds EXCEPT ![p] = @ \ {rl[p]}]
    /\ sent' = sent \cup {spent[p]}
    /\ dbl' = (dbl \/ (spent[p] \in sent /\ spent[p] \notin orphaned))
    /\ orphaned' = orphaned \cup {spent[p]}
    /\ UNCHANGED <<Files, lk, nextIno, MVars, path, sl, rl, base, writes, refreshed, spent, pair,
                   acked, overlap, badEnd>>

GrantRefused(p) ==
    /\ pc[p] = "granting"
    /\ spent[p] \notin live
    /\ pc' = [pc EXCEPT ![p] = "failed"]
    /\ holds' = [holds EXCEPT ![p] = @ \ {rl[p]}]
    /\ sent' = sent \cup {spent[p]}
    /\ dbl' = (dbl \/ (spent[p] \in sent /\ spent[p] \notin orphaned))
    /\ UNCHANGED <<Files, lk, nextIno, live, nextTok, MVars, path, sl, rl, base, writes, refreshed,
                   spent, pair, acked, orphaned, overlap, badEnd>>

\* The save: one locked update of the path, written only over the token the
\* refresh spent; a missing file is a fresh store, saved as it is
\* (tokens.rs:115-188, mod.rs:752-774). The refresh lock is released.
RefreshSaves(p) ==
    /\ pc[p] = "rotated"
    /\ LET q == path[p]
           f == Read(q)
           i == OpenIno(q)
       IN /\ FreeFor(p, i)
          /\ IF Refused(q)
             THEN /\ pc' = [pc EXCEPT ![p] = "failed"]
                  /\ UNCHANGED <<x0, fx0, mg, ay, lk, nextIno>>
             ELSE LET g == IF f.ex THEN f ELSE Fresh
                      c == IF g.rt = spent[p]
                           THEN [g EXCEPT !.rt = IF Variant = "saveSpent" THEN spent[p] ELSE pair[p]]
                           ELSE g
                  IN /\ x0' = CASE q = "x0"                  -> "file"
                               [] q = "ay" /\ x0 = "none"   -> "dir"
                               [] OTHER                     -> x0
                     /\ fx0' = IF q = "x0" THEN c ELSE fx0
                     /\ mg' = IF q = "mg" THEN c ELSE mg
                     /\ ay' = IF q = "ay" THEN c ELSE ay
                     /\ lk' = OpenLk(q)
                     /\ nextIno' = OpenNext(q)
                     /\ pc' = [pc EXCEPT ![p] = "ok"]
          /\ overlap' = (overlap \/ (p # "W" /\ WOpenOn({q})))
    /\ holds' = [holds EXCEPT ![p] = @ \ {rl[p]}]
    /\ UNCHANGED <<bk, live, nextTok, MVars, path, sl, rl, base, writes, refreshed, spent, pair,
                   acked, sent, dbl, orphaned, badEnd>>

W4StartsRefresh == RefreshStarts("W")
W4Rereads == RefreshRereads("W")
W4Granted == GrantAnswered("W")
W4AnswerLost == GrantLost("W")
W4Refused == GrantRefused("W")
W4Saves == RefreshSaves("W")
R1StartsRefresh == RefreshStarts("R")
R1Rereads == RefreshRereads("R")
R1Granted == GrantAnswered("R")
R1AnswerLost == GrantLost("R")
R1Refused == GrantRefused("R")
R1Saves == RefreshSaves("R")

Done ==
    /\ mpc = "idle"
    /\ UNCHANGED vars

Next ==
    \/ M1Starts \/ MTakes \/ MChecksStranded \/ M3KeepsBackup \/ M4MakesDir \/ M5FinishesMove
    \/ M6RenamesAside \/ M7MakesDir \/ M9PutsBack \/ M8RenamesInto \/ M10RemovesLocks
    \/ M11Releases \/ MCrash
    \/ W1Locates \/ W2OpensLock \/ W3Reads \/ W3Saves
    \/ W4StartsRefresh \/ W4Rereads \/ W4Granted \/ W4AnswerLost \/ W4Refused \/ W4Saves
    \/ OWritesStore
    \/ R0Locates \/ R1StartsRefresh \/ R1Rereads \/ R1Granted \/ R1AnswerLost \/ R1Refused \/ R1Saves
    \/ Done

Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
(* Rules.                                                                  *)

\* Every write a caller saw succeed, and what the store held before the move,
\* is in the store the next call opens.
NoLostWrite == ({0} \cup acked) \subseteq Current.w

\* A file that holds a store is never removed or overwritten; once it is
\* no longer the store, it is kept as .bak.
StrandedKept == ({0} \cup acked) \subseteq AllWrites

\* Two processes never run a read-modify-write of the same store file at once.
OneWriterAtATime == ~overlap

\* After a crash at any point of a move, the next adopt_directory_layout
\* leaves one store.
OneStoreAfterCrash == ~badEnd

\* No refresh token is sent in two grants (the store-writers rule).
SingleSpend == ~dbl

\* When a refresh returns success, the store the next call opens holds a
\* refresh token X still accepts (the store-writers rule).
LiveAfterRefresh ==
    \A p \in Procs : pc[p] = "ok" => (Current.rt \in live \/ Current.rt \in orphaned)

\* While a refresh's grant is out, the file it reread under the refresh lock
\* stays at its path, and the path can still keep the answer (the
\* store-writers NoGrantWithoutKeep, carried across the move).
KeptUntilSaved ==
    \A p \in Procs : pc[p] \in {"granting", "rotated"} =>
        (Read(path[p]).ex /\ ~Refused(path[p]))

=============================================================================
