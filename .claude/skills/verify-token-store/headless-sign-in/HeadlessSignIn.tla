---------------------------- MODULE HeadlessSignIn ----------------------------
(***************************************************************************)
(* The headless sign-in (xr auth oauth2 --no-browser, steps 1 and 2),      *)
(* composed with the move of ~/.xurl into ~/.xurl/auth.yml.                *)
(*                                                                         *)
(* M is adopt_directory_layout at the grain of its renames of the store    *)
(* and of the pending file, run by the first xr call and again by a later  *)
(* one after a crash or a directory that could not be made. S1 runs are    *)
(* step 1, each for an app; S2 runs are step 2, each with a redirect URL   *)
(* the user pasted. An "xr" run locates the store once its own move ends   *)
(* (an xr whose move failed keeps ~/.xurl); an "emb" run is an embedder    *)
(* that locates the store as locate_store does, at any time, and gets no   *)
(* hint. The user consents to a flow's authorize URL, and X binds a code   *)
(* to it that it redeems once (A3). T ends a flow's 15-minute window.      *)
(*                                                                         *)
(* Paths: "D" is ~/.xurl, "G" ~/.xurl.migrating, "S" ~/.xurl/auth.yml.     *)
(* Each has a pending file beside it (<path>.pending) holding a flow id,   *)
(* or 0. Flow 1 is a flow saved before the move (OldFlow); S1 run i saves  *)
(* flow i + 1.                                                             *)
(*                                                                         *)
(* Guards names the code's safeguards, and the code carries all three.      *)
(* "runApp": step 2 stores the tokens under the app it resolved when it    *)
(* loaded the store. "keepNewestFlow": a carried pending file replaces     *)
(* none at the new path, and a call carries one a crash left behind.       *)
(* "lockExchange": step 2 holds the refresh lock beside its store while it *)
(* sends the code, saves the tokens, and deletes the flow, and the move    *)
(* waits for it. Dropping one gives a broken variant.                      *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    Setting,       \* which step 1 and step 2 runs there are
    MaxCrash,      \* crashes of M
    MkdirFails,    \* the move's directory can fail to be made, once
    OldFlow,       \* a flow for app A beside the single-file store at the start
    SharedClient,  \* apps A and B share one client id
    Expiry,        \* T may end a flow's window
    MaxConsents,
    BadUrl,        \* a step 2 may be given a URL that does not parse
    Guards,        \* a subset of {"runApp", "keepNewestFlow", "lockExchange"}
    Variant        \* "code", or a broken variant that drops one check or step

\* Each run: the app its --app names ("dflt" for none) and its kind.
Run(a, k) == [app |-> a, kind |-> k]
S1Runs == CASE Setting = "one"      -> <<Run("dflt", "xr")>>
            [] Setting = "twoApps"  -> <<Run("dflt", "xr"), Run("B", "xr")>>
            [] Setting = "twoS2"    -> <<Run("dflt", "xr")>>
            [] Setting = "wrongApp" -> <<Run("A", "xr")>>
            [] Setting = "emb"      -> <<Run("dflt", "emb")>>
            [] Setting = "embS2"    -> <<Run("dflt", "xr")>>
S2Runs == CASE Setting = "one"      -> <<Run("dflt", "xr")>>
            [] Setting = "twoApps"  -> <<Run("dflt", "xr"), Run("B", "xr")>>
            [] Setting = "twoS2"    -> <<Run("dflt", "xr"), Run("dflt", "xr")>>
            [] Setting = "wrongApp" -> <<Run("B", "xr")>>
            [] Setting = "emb"      -> <<Run("dflt", "xr")>>
            [] Setting = "embS2"    -> <<Run("dflt", "emb")>>

N1 == Len(S1Runs)
N2 == Len(S2Runs)
Flows == 1..(N1 + 1)
Paths == {"D", "G", "S"}
Apps == {"A", "B"}
MaxRuns == 1 + MaxCrash + (IF MkdirFails THEN 1 ELSE 0)

Client(a) == IF SharedClient THEN "c" ELSE a
NoHint == [k |-> "none", app |-> "none", url |-> 0, flow |-> 0]

VARIABLES
    loc,        \* where the store sits: "D", "G", or "S"
    pf,         \* path -> the flow in the pending file beside it (0: none)
    dflt,       \* the store's default app
    creds,      \* apps holding a login
    logins,     \* each login stored: the app it is under and the app of the flow it came from
    fApp, fClient,
    saved, expired, consented, redeemed,
    latest,     \* the flow the last step 1 saved
    gone,       \* flows a step 2 deleted
    \* M
    mpc, mRuns, mCrashes, mFails, mLast,
    \* S1 runs
    s1pc, s1path, s1app,
    \* S2 runs
    s2pc, s2path, s2run, s2flow, s2url,
    \* History
    hint,       \* the step xr handed out at a refusal, for the state right after it
    lost,       \* a code X redeemed whose tokens the store refused
    foreignDel  \* a step 2 deleted a flow other than the one it read

vars == <<loc, pf, dflt, creds, logins, fApp, fClient, saved, expired, consented, redeemed,
          latest, gone, mpc, mRuns, mCrashes, mFails, mLast, s1pc, s1path, s1app,
          s2pc, s2path, s2run, s2flow, s2url, hint, lost, foreignDel>>
Store == <<dflt, creds, logins>>
FlowVars == <<fApp, fClient, saved, expired, consented, redeemed, latest, gone>>
MVars == <<mpc, mRuns, mCrashes, mFails, mLast>>
S1Vars == <<s1pc, s1path, s1app>>
S2Vars == <<s2pc, s2path, s2run, s2flow, s2url>>

Init ==
    /\ loc = "D"
    /\ pf = [p \in Paths |-> IF p = "D" /\ OldFlow THEN 1 ELSE 0]
    /\ dflt = "A"
    /\ creds = {}
    /\ logins = {}
    /\ fApp = [f \in Flows |-> IF f = 1 THEN "A" ELSE "none"]
    /\ fClient = [f \in Flows |-> IF f = 1 THEN Client("A") ELSE "none"]
    /\ saved = IF OldFlow THEN {1} ELSE {}
    /\ expired = {}
    /\ consented = {}
    /\ redeemed = {}
    /\ latest = IF OldFlow THEN 1 ELSE 0
    /\ gone = {}
    /\ mpc = "idle"
    /\ mRuns = 0
    /\ mCrashes = 0
    /\ mFails = 0
    /\ mLast = "none"
    /\ s1pc = [i \in 1..N1 |-> "init"]
    /\ s1path = [i \in 1..N1 |-> "none"]
    /\ s1app = [i \in 1..N1 |-> "none"]
    /\ s2pc = [j \in 1..N2 |-> "init"]
    /\ s2path = [j \in 1..N2 |-> "none"]
    /\ s2run = [j \in 1..N2 |-> "none"]
    /\ s2flow = [j \in 1..N2 |-> 0]
    /\ s2url = [j \in 1..N2 |-> 0]
    /\ hint = NoHint
    /\ lost = FALSE
    /\ foreignDel = FALSE

----------------------------------------------------------------------------
(* Helpers.                                                                *)

\* A single-file store, or one a crash left stranded, waits for a move.
WorkRemains == loc \in {"D", "G"}

\* An xr call locates the store once its own run of the move has ended: in
\* the directory, or at ~/.xurl when that run could not make the directory.
XrCanLocate == mpc = "idle" /\ (loc = "S" \/ (loc = "D" /\ mLast = "mkdirFail"))
XrPath == loc

\* locate_store: the store where it sits, mid-move included.
CanLocate(kind) == IF kind = "xr" THEN XrCanLocate ELSE TRUE

\* The store at p keeps tokens: p is where the store sits, and a save through
\* a path the move retired is refused (refuse_if_load_failed, mod.rs:900-915;
\* moved_to, layout.rs:190-211). M holds locks of ~/.xurl and
\* ~/.xurl.migrating while it runs, so a save through either waits for it.
Keeps(p) == p = loc
SaveWaits(p) == mpc # "idle" /\ p \in {"D", "G"}

\* The carry of the pending file beside src into auth.yml.pending
\* (carry_pending, layout.rs:369-389). Under keepNewestFlow it replaces no
\* file already there, and drops the older one instead.
Carry(q, src) ==
    IF Variant = "noCarry" \/ q[src] = 0 THEN q
    ELSE IF "keepNewestFlow" \in Guards /\ q["S"] # 0 THEN [q EXCEPT ![src] = 0]
    ELSE [q EXCEPT !["S"] = q[src], ![src] = 0]
\* The finish carries the file beside the stranded store, then the one beside
\* ~/.xurl (layout.rs:290-293): a flow beside ~/.xurl.migrating was saved
\* while the store was stranded, after any beside ~/.xurl. Without
\* keepNewestFlow the order is the other way, and the later carry replaces
\* the earlier.
CarryBoth(q) == IF "keepNewestFlow" \in Guards THEN Carry(Carry(q, "G"), "D")
                ELSE Carry(Carry(q, "D"), "G")
\* A pending file a crash left behind.
Leftover == pf["D"] # 0 \/ pf["G"] # 0
\* The pending file a step 2 run started now reads. Once the store sits in
\* its directory, that run finds nothing to move and carries a leftover file
\* itself, under no lock, whatever M is doing. Before then it waits for the
\* move, or makes its own: the move carries ~/.xurl.pending into the
\* directory, and a finish carries both.
FreshPending ==
    CASE "keepNewestFlow" \in Guards /\ loc = "S" -> CarryBoth(pf)["S"]
      [] mpc = "release"                     -> pf["S"]
      [] loc = "D" \/ mpc \in {"locked", "aside", "dirMade", "into"}
                                             -> Carry(pf, "D")["S"]
      [] loc = "G" \/ mpc = "finCarry"       -> CarryBoth(pf)["S"]
      [] OTHER                               -> pf["S"]

\* The app a run with --app a acts as now.
AppNow(a) == IF a = "dflt" THEN dflt ELSE a

\* A flow whose code some step 2 sent, and whose sign-in that run carries on.
SignedInBy(f) == \E j \in 1..N2 : s2flow[j] = f /\ s2pc[j] \in {"sent", "saved", "promoted", "done"}

\* The step a hint hands out succeeds when X answers: step 1 again always
\* does here, since a new xr run locates the store where it is. Step 2 again
\* reads the pending file a new run reads, and needs a live flow of the
\* app's client whose code X has not redeemed for another run; a URL the
\* step leaves to the user (0) is that flow's. A refusal whose flow another
\* step 2 run is signing in with needs no step.
CanSucceed(h) ==
    CASE h.k = "none" -> TRUE
      [] h.k = "s1"   -> TRUE
      [] h.flow # 0 /\ SignedInBy(h.flow) -> TRUE
      [] OTHER ->
         LET f == FreshPending
         IN /\ f # 0
            /\ f \notin expired
            /\ Client(AppNow(h.app)) = fClient[f]
            /\ (h.url = 0 \/ h.url = f)
            /\ (f \notin redeemed \/ SignedInBy(f))

----------------------------------------------------------------------------
(* M: adopt_directory_layout (layout.rs:107-155).                          *)

\* Under lockExchange a step 2 holds its path's refresh lock from before it
\* sends the code until it has deleted the flow (oauth2.rs:195-199, :281),
\* and the move waits for it (layout.rs:122, :272, :319).
Exchanging(p) ==
    \E j \in 1..N2 : s2pc[j] \in {"sent", "saved", "promoted"} /\ s2path[j] = p

MStarts ==
    /\ mpc = "idle"
    /\ WorkRemains
    /\ mRuns < MaxRuns
    /\ ("lockExchange" \in Guards => ~Exchanging("D") /\ ~Exchanging("G"))
    /\ mRuns' = mRuns + 1
    /\ mpc' = IF loc = "G" THEN "finish" ELSE "locked"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

\* finish_interrupted_move: the stranded file renamed into the directory
\* (layout.rs:265-289).
MFinishes ==
    /\ mpc = "finish"
    /\ loc' = "S"
    /\ mpc' = "finCarry"
    /\ hint' = NoHint
    /\ UNCHANGED <<pf, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

\* move_sidecars(aside), then move_sidecars(dir): each pending file carried
\* to auth.yml.pending (layout.rs:290-293, :359-362).
MFinCarries ==
    /\ mpc = "finCarry"
    /\ pf' = CarryBoth(pf)
    /\ mpc' = "release"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

MRenamesAside ==
    /\ mpc = "locked"
    /\ loc' = "G"
    /\ mpc' = "aside"
    /\ hint' = NoHint
    /\ UNCHANGED <<pf, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

MMakesDir ==
    /\ mpc = "aside"
    /\ mpc' = "dirMade"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

\* The directory cannot be made: the file goes back and the run's xr call
\* keeps ~/.xurl (layout.rs:327-330, :144-152).
MPutsBack ==
    /\ mpc = "aside"
    /\ MkdirFails
    /\ mFails = 0
    /\ mFails' = 1
    /\ loc' = "D"
    /\ mpc' = "idle"
    /\ mLast' = "mkdirFail"
    /\ hint' = NoHint
    /\ UNCHANGED <<pf, Store, FlowVars, mRuns, mCrashes, S1Vars, S2Vars, lost, foreignDel>>

MRenamesInto ==
    /\ mpc = "dirMade"
    /\ loc' = "S"
    /\ mpc' = "into"
    /\ hint' = NoHint
    /\ UNCHANGED <<pf, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

\* move_sidecars(dir): ~/.xurl.pending carried to auth.yml.pending
\* (layout.rs:133-134).
MCarries ==
    /\ mpc = "into"
    /\ pf' = Carry(pf, "D")
    /\ mpc' = "release"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, Store, FlowVars, mRuns, mCrashes, mFails, mLast, S1Vars, S2Vars, lost, foreignDel>>

MReleases ==
    /\ mpc = "release"
    /\ mpc' = "idle"
    /\ mLast' = "ok"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, mRuns, mCrashes, mFails, S1Vars, S2Vars, lost, foreignDel>>

MCrash ==
    /\ mpc # "idle"
    /\ mCrashes < MaxCrash
    /\ mCrashes' = mCrashes + 1
    /\ mpc' = "idle"
    /\ mLast' = "crash"
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, mRuns, mFails, S1Vars, S2Vars, lost, foreignDel>>

\* keepNewestFlow: a call that finds nothing to move carries a leftover
\* pending file, replacing nothing. It takes no lock, so M may be mid-run
\* (layout.rs:112-117).
XrCarriesLeftover ==
    /\ "keepNewestFlow" \in Guards
    /\ loc = "S"
    /\ Leftover
    /\ CarryBoth(pf) # pf
    /\ pf' = CarryBoth(pf)
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, Store, FlowVars, MVars, S1Vars, S2Vars, lost, foreignDel>>

----------------------------------------------------------------------------
(* S1: run_remote_step1 (oauth2.rs:426-458).                               *)

\* The run locates the store and loads it (runner.rs:443 for xr), resolving
\* the app it acts as (client_app, auth/mod.rs:121-128).
S1Locates(i) ==
    /\ s1pc[i] = "init"
    /\ CanLocate(S1Runs[i].kind)
    /\ s1pc' = [s1pc EXCEPT ![i] = "located"]
    /\ s1path' = [s1path EXCEPT ![i] = loc]
    /\ s1app' = [s1app EXCEPT ![i] = AppNow(S1Runs[i].app)]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, MVars, S2Vars, lost, foreignDel>>

\* check_remote_step1: refuse_unless_store_keeps on the view the run loaded,
\* which it does not read again (oauth2.rs:512-520, :543-546). That view
\* loaded from where the store sat, so the check passes, and a move since the
\* load does not refuse the run.
S1Checks(i) ==
    /\ s1pc[i] = "located"
    /\ s1pc' = [s1pc EXCEPT ![i] = "checked"]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, MVars, s1path, s1app, S2Vars, lost, foreignDel>>

\* pending::save: the flow written beside the store the run located, by
\* rename, with no lock and no look at where the store sits now
\* (pending.rs:127-134).
S1Saves(i) ==
    /\ s1pc[i] = "checked"
    /\ LET f == i + 1
       IN /\ pf' = [pf EXCEPT ![s1path[i]] = f]
          /\ fApp' = [fApp EXCEPT ![f] = s1app[i]]
          /\ fClient' = [fClient EXCEPT ![f] = Client(s1app[i])]
          /\ saved' = saved \cup {f}
          /\ latest' = f
    /\ s1pc' = [s1pc EXCEPT ![i] = "done"]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, Store, expired, consented, redeemed, gone, MVars, s1path, s1app, S2Vars,
                   lost, foreignDel>>

----------------------------------------------------------------------------
(* The user and X.                                                         *)

Consents(f) ==
    /\ f \in saved
    /\ f \notin consented
    /\ Cardinality(consented) < MaxConsents
    /\ consented' = consented \cup {f}
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, fApp, fClient, saved, expired, redeemed, latest, gone, MVars,
                   S1Vars, S2Vars, lost, foreignDel>>

\* T: a flow's 15-minute window ends, though not while a step 2 is between
\* its read of a flow and its send of the code, a window of microseconds.
Expires(f) ==
    /\ Expiry
    /\ f \in saved
    /\ f \notin expired
    /\ \A j \in 1..N2 : s2pc[j] \notin {"loaded", "checked"}
    /\ expired' = expired \cup {f}
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, fApp, fClient, saved, consented, redeemed, latest, gone, MVars,
                   S1Vars, S2Vars, lost, foreignDel>>

----------------------------------------------------------------------------
(* S2: run_remote_step2 (oauth2.rs:479-503) and the step xr hands out      *)
(* (sign_in_again_hint, redirect_url_again_hint, pending_app_hint:         *)
(* crates/xurl-cli/src/cli/hints.rs:952-1110).                             *)

\* A refusal of step 2 after its flow is read: under deleteOnFail the flow
\* file goes first. The hint is chosen after it, as xr chooses it.
Pf2(j) == IF Variant = "deleteOnFail" THEN [pf EXCEPT ![s2path[j]] = 0] ELSE pf

Refuses2(j, h) ==
    /\ s2pc' = [s2pc EXCEPT ![j] = "refused"]
    /\ hint' = IF S2Runs[j].kind = "xr" THEN h ELSE NoHint

S1Again(j) == [k |-> "s1", app |-> S2Runs[j].app, url |-> 0, flow |-> s2flow[j]]

\* The user pastes a redirect URL: a consented flow's, or (BadUrl) one that
\* does not parse.
S2Locates(j) ==
    /\ s2pc[j] = "init"
    /\ CanLocate(S2Runs[j].kind)
    /\ \E u \in consented \cup (IF BadUrl THEN {0} ELSE {}) :
          s2url' = [s2url EXCEPT ![j] = u]
    /\ s2pc' = [s2pc EXCEPT ![j] = "located"]
    /\ s2path' = [s2path EXCEPT ![j] = loc]
    /\ s2run' = [s2run EXCEPT ![j] = AppNow(S2Runs[j].app)]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, Store, FlowVars, MVars, S1Vars, s2flow, lost, foreignDel>>

\* pending::load: a missing file is refused; an expired one is deleted, then
\* refused, in a step of its own (pending.rs:150-156).
S2Loads(j) ==
    /\ s2pc[j] = "located"
    /\ LET f == pf[s2path[j]]
       IN CASE f = 0 ->
                 /\ Refuses2(j, S1Again(j))
                 /\ UNCHANGED <<pf, s2flow, gone, foreignDel>>
            [] f \in expired ->
                 /\ s2pc' = [s2pc EXCEPT ![j] = "expiredRead"]
                 /\ s2flow' = [s2flow EXCEPT ![j] = f]
                 /\ hint' = NoHint
                 /\ UNCHANGED <<pf, gone, foreignDel>>
            [] OTHER ->
                 /\ s2pc' = [s2pc EXCEPT ![j] = "loaded"]
                 /\ s2flow' = [s2flow EXCEPT ![j] = f]
                 /\ hint' = NoHint
                 /\ UNCHANGED <<pf, gone, foreignDel>>
    /\ UNCHANGED <<loc, Store, fApp, fClient, saved, expired, consented, redeemed, latest, MVars,
                   S1Vars, s2path, s2run, s2url, lost>>

S2DeletesExpired(j) ==
    /\ s2pc[j] = "expiredRead"
    /\ LET q == s2path[j]
       IN /\ pf' = [pf EXCEPT ![q] = 0]
          /\ gone' = gone \cup ({pf[q]} \ {0})
          /\ foreignDel' = (foreignDel \/ pf[q] \notin {0, s2flow[j]})
    /\ Refuses2(j, S1Again(j))
    /\ UNCHANGED <<loc, Store, fApp, fClient, saved, expired, consented, redeemed, latest, MVars,
                   S1Vars, s2path, s2run, s2flow, s2url, lost>>

\* check_flow, then redirect_code (oauth2.rs:550-608). pending_app_hint
\* reads the pending file again: step 2 again under the flow's app when the
\* store holds it and the run is not on it (the app its snapshot resolved as
\* it started), step 1 again otherwise (hints.rs:1082-1110).
S2Checks(j) ==
    /\ s2pc[j] = "loaded"
    /\ LET g == s2flow[j]
           q == s2path[j]
           pf2 == Pf2(j)
           peek == pf2[q]
           appHint == IF peek # 0 /\ peek \notin expired /\ fApp[peek] # s2run[j]
                      THEN [k |-> "s2", app |-> fApp[peek], url |-> 0, flow |-> g]
                      ELSE S1Again(j)
       IN CASE Variant # "noClientCheck" /\ Client(s2run[j]) # fClient[g] ->
                 /\ pf' = pf2
                 /\ Refuses2(j, appHint)
            [] s2url[j] = 0 ->
                 /\ pf' = pf2
                 /\ Refuses2(j, [k |-> "s2", app |-> S2Runs[j].app, url |-> 0, flow |-> g])
            [] s2url[j] # g ->
                 /\ pf' = pf2
                 /\ Refuses2(j, S1Again(j))
            [] OTHER ->
                 /\ s2pc' = [s2pc EXCEPT ![j] = "checked"]
                 /\ hint' = NoHint
                 /\ UNCHANGED pf
    /\ UNCHANGED <<loc, Store, FlowVars, MVars, S1Vars, s2path, s2run, s2flow, s2url, lost, foreignDel>>

\* exchange_code_for_token: under the refresh lock the store reloaded must
\* keep tokens (the refusal's message says to retry, so the step is the same
\* step 2 again), then the code goes to X, which redeems it once
\* (oauth2.rs:186-223).
S2Sends(j) ==
    /\ s2pc[j] = "checked"
    /\ ("lockExchange" \in Guards => ~SaveWaits(s2path[j]))
    /\ LET u == s2url[j]
           pf2 == Pf2(j)
       IN CASE Variant # "noKeepCheck" /\ ~Keeps(s2path[j]) ->
                 /\ pf' = pf2
                 /\ Refuses2(j, [k |-> "s2", app |-> S2Runs[j].app, url |-> u, flow |-> s2flow[j]])
                 /\ UNCHANGED redeemed
            [] u \in redeemed ->
                 /\ pf' = pf2
                 /\ Refuses2(j, S1Again(j))
                 /\ UNCHANGED redeemed
            [] OTHER ->
                 /\ redeemed' = redeemed \cup {u}
                 /\ s2pc' = [s2pc EXCEPT ![j] = "sent"]
                 /\ hint' = NoHint
                 /\ UNCHANGED pf
    /\ UNCHANGED <<loc, Store, fApp, fClient, saved, expired, consented, latest, gone, MVars, S1Vars,
                   s2path, s2run, s2flow, s2url, lost, foreignDel>>

\* The app the tokens are stored under: under runApp the app the run checked
\* the flow against (oauth2.rs:486), otherwise the run's --app, or the default
\* app the store names at the save when the run named none.
SaveApp(j) == IF "runApp" \in Guards THEN s2run[j] ELSE AppNow(S2Runs[j].app)

\* put_*_oauth2_token: one locked update of the path the run located
\* (oauth2.rs:244-267, tokens.rs:87-108). A store that moved refuses it, and
\* the code X redeemed is spent.
S2Saves(j) ==
    /\ s2pc[j] = "sent"
    /\ ~SaveWaits(s2path[j])
    /\ IF Keeps(s2path[j])
       THEN /\ logins' = logins \cup {[app |-> SaveApp(j), flowApp |-> fApp[s2flow[j]]]}
            /\ creds' = creds \cup {SaveApp(j)}
            /\ s2pc' = [s2pc EXCEPT ![j] = "saved"]
            /\ hint' = NoHint
            /\ UNCHANGED lost
       ELSE /\ lost' = TRUE
            /\ Refuses2(j, [k |-> "s2", app |-> S2Runs[j].app, url |-> s2url[j], flow |-> s2flow[j]])
            /\ UNCHANGED <<logins, creds>>
    /\ UNCHANGED <<loc, pf, dflt, FlowVars, MVars, S1Vars, s2path, s2run, s2flow, s2url, foreignDel>>

\* promote_to_default_if_first_credentialed: the app the tokens went under
\* becomes the default when the default app holds no credentials
\* (oauth2.rs:272-276, mod.rs:499-519). Without runApp the call names only
\* the run's --app.
S2Promotes(j) ==
    /\ s2pc[j] = "saved"
    /\ ~SaveWaits(s2path[j])
    /\ LET a == IF "runApp" \in Guards THEN s2run[j] ELSE S2Runs[j].app
       IN dflt' = IF a # "dflt" /\ a # dflt /\ dflt \notin creds /\ Keeps(s2path[j]) THEN a ELSE dflt
    /\ s2pc' = [s2pc EXCEPT ![j] = "promoted"]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, pf, creds, logins, FlowVars, MVars, S1Vars, s2path, s2run, s2flow, s2url,
                   lost, foreignDel>>

\* pending::delete, before the refresh lock is released: whatever the pending
\* file holds now (oauth2.rs:278-282, pending.rs:266-272).
S2Deletes(j) ==
    /\ s2pc[j] = "promoted"
    /\ LET q == s2path[j]
       IN /\ pf' = [pf EXCEPT ![q] = 0]
          /\ gone' = gone \cup ({pf[q]} \ {0})
          /\ foreignDel' = (foreignDel \/ pf[q] \notin {0, s2flow[j]})
    /\ s2pc' = [s2pc EXCEPT ![j] = "done"]
    /\ hint' = NoHint
    /\ UNCHANGED <<loc, Store, fApp, fClient, saved, expired, consented, redeemed, latest, MVars,
                   S1Vars, s2path, s2run, s2flow, s2url, lost>>

Next ==
    \/ MStarts \/ MFinishes \/ MFinCarries \/ MRenamesAside \/ MMakesDir \/ MPutsBack
    \/ MRenamesInto \/ MCarries \/ MReleases \/ MCrash \/ XrCarriesLeftover
    \/ \E i \in 1..N1 : S1Locates(i) \/ S1Checks(i) \/ S1Saves(i)
    \/ \E f \in Flows : Consents(f) \/ Expires(f)
    \/ \E j \in 1..N2 : S2Locates(j) \/ S2Loads(j) \/ S2DeletesExpired(j) \/ S2Checks(j)
                        \/ S2Sends(j) \/ S2Saves(j) \/ S2Promotes(j) \/ S2Deletes(j)

Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
(* Rules.                                                                  *)

\* Step 2 stores the tokens only under the app step 1 saved in the flow.
SavedUnderStep1App == \A l \in logins : l.app = l.flowApp

\* The code is sent only when the store can keep the tokens.
CodeOnlyWhenKept == ~lost

\* Every refusal of step 1 or step 2 leaves a state from which the step xr
\* hands out succeeds when X answers.
RefusalRestarts == CanSucceed(hint)

\* The flow step 1 saved is the flow step 2 reads, across the move: once no
\* run of the move is going, the last flow saved, while it is live and no
\* step 2 has deleted it, is the one a new step 2 reads.
FlowSurvivesMove ==
    (mpc = "idle" /\ latest # 0 /\ latest \notin expired \cup gone) => FreshPending = latest

\* Not a rule: a step 2 deletes only the flow it read.
OwnFlowDeleted == ~foreignDel

=============================================================================
