---------------------------- MODULE StoreWriters ----------------------------
(***************************************************************************)
(* The writers of the token store under an OAuth2 refresh.                 *)
(*                                                                         *)
(* P is one process refreshing an expired OAuth2 login. Under              *)
(* Writer = "store" it runs refresh_oauth2_token; under "rotated" it is an *)
(* in-code OAuth2Credential that StoreRefreshHook persists through         *)
(* on_token_rotated. Writer = "hook" is a broken variant: the hook stores  *)
(* through on_token_refreshed, which does not check which login minted     *)
(* the pair. The peer stands for every other process writing the same      *)
(* store: each of its acts is one locked TokenStore::update. live is the   *)
(* set of refresh tokens X still accepts (A1).                             *)
(*                                                                         *)
(* A token is <<lineage, generation>>: a lineage is one login (one         *)
(* sign-in), generation 0 is the expired token the store started with, and *)
(* X mints each later one. Apps "A" and "B" are registered; "D" is the     *)
(* "default" app active_app_or_create inserts into a store with none.      *)
(* Slots "a" and "b" are labels, "u" the unnamed slot.                     *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
    Writer,            \* "store" | "hook" | "rotated"
    RefreshLockHolds,  \* FALSE: a filesystem that ignores flock (A2)
    AppPinned,         \* TRUE: --app A, or refresh_hook_for("A"); FALSE: the default app, resolved at each access
    Variant,           \* "code" or a broken variant (R5)
    MaxPeer,           \* peer acts at most
    Shapes,            \* starting stores, a subset of {"named", "namedNoId", "unnamed"}
    BHolds,            \* whether app B starts with a login, a subset of BOOLEAN
    Peers,             \* the peer acts this config enables
    AppAtRead          \* TRUE: P writes into the app P3 read from; FALSE is a broken variant that resolves it again

Apps  == {"A", "B", "D"}
Slots == {"a", "b", "u"}
None  == <<0, 0>>
NoMark == <<99, 99>>
Lin(t) == t[1]
Expired(t) == t[2] = 0
EndPhases == {"done_ok", "failed", "dead"}

VARIABLES
    st,          \* the store file: [apps, defApp, tok, defUser]
    writable,    \* FALSE once a save can no longer write the store (E1)
    live,        \* refresh tokens X still accepts
    minted,      \* generations X has minted
    pc,          \* P's phase
    pApp,        \* the app P3 resolved
    pSlot,       \* the slot P read its login from ("u" is the unnamed slot)
    pSpent,      \* the refresh token P sends
    pPair,       \* the token X gave P
    pLin,        \* the login P is refreshing
    pHasId,      \* whether P's login carries its account id
    pView,       \* P's in-memory view (Init's store; P3's under noReloadLocked)
    peerActs, signedIn,
    \* History, each set only as its comment says.
    sent,          \* refresh tokens sent in a grant, by P or the peer
    dbl,           \* a refresh token went out in a second grant, its first answer in hand
    orphaned,      \* tokens whose rotated pair never reached the client or the store (A1)
    wrongLanding,  \* P wrote a pair or an answer where its login did not sit
    peerMark,      \* per slot, a token the peer stored there since P last read the store
    gone,          \* logins the peer replaced or cleared since P last read the store
    removedMark,   \* apps the peer removed since P last read the store
    touched,       \* logins the peer replaced or cleared, ever
    grantUnkept,   \* a grant went out while no check under the lock found the store writable
    reqBeforeSave, \* a request went out between X's answer and the save
    e1Late         \* the store stopped being writable after P's check under the lock

vars == <<st, writable, live, minted, pc, pApp, pSlot, pSpent, pPair, pLin, pHasId, pView,
          peerActs, signedIn, sent, dbl, orphaned, wrongLanding, peerMark, gone, removedMark, touched,
          grantUnkept, reqBeforeSave, e1Late>>

Empty == [x \in Apps |-> [s \in Slots |-> None]]
NoMarks == [x \in Apps |-> [s \in Slots |-> NoMark]]

StartStore(shape, bHolds) ==
    [apps    |-> {"A", "B"},
     defApp  |-> "A",
     tok     |-> [Empty EXCEPT
                    !["A"] = IF shape = "unnamed"
                             THEN [s \in Slots |-> IF s = "u" THEN <<1, 0>> ELSE None]
                             ELSE [s \in Slots |-> CASE s = "a" -> <<1, 0>>
                                                     [] s = "b" -> <<2, 0>>
                                                     [] OTHER   -> None],
                    !["B"] = [s \in Slots |-> IF s = "a" /\ bHolds THEN <<3, 0>> ELSE None]],
     defUser |-> [x \in Apps |-> IF x = "A" /\ shape # "unnamed" THEN "a" ELSE ""]]

Init ==
    \E shape \in Shapes, bHolds \in BHolds :
        /\ st = StartStore(shape, bHolds)
        /\ pView = st
        /\ pHasId = (shape = "named")
        /\ writable = TRUE
        /\ live = {<<1, 0>>, <<2, 0>>, <<3, 0>>}
        /\ minted = 0
        /\ pc = "start"
        /\ pApp = "A"
        /\ pSlot = "none"
        /\ pSpent = None
        /\ pPair = None
        /\ pLin = 1
        /\ peerActs = 0
        /\ signedIn = FALSE
        /\ sent = {}
        /\ dbl = FALSE
        /\ orphaned = {}
        /\ wrongLanding = FALSE
        /\ peerMark = NoMarks
        /\ gone = {}
        /\ removedMark = {}
        /\ touched = {}
        /\ grantUnkept = FALSE
        /\ reqBeforeSave = FALSE
        /\ e1Late = FALSE

----------------------------------------------------------------------------
(* Store helpers, each the function the code runs.                         *)

\* The app a read or a write resolves: --app A, or the default app now.
AppOf(s0) == IF AppPinned THEN "A" ELSE s0.defApp

\* stored_oauth2_user with no username: the default user when its login is
\* there, the first named login, then the unnamed slot (oauth2.rs:624-640,
\* tokens.rs:600-611).
ReadSlot(s0, x) ==
    IF x \notin s0.apps THEN "none"
    ELSE IF s0.defUser[x] # "" /\ s0.tok[x][s0.defUser[x]] # None THEN s0.defUser[x]
    ELSE IF s0.tok[x]["a"] # None THEN "a"
    ELSE IF s0.tok[x]["b"] # None THEN "b"
    ELSE IF s0.tok[x]["u"] # None THEN "u"
    ELSE "none"

\* MintedFrom::destination (tokens.rs:830-854): <<slot, drop_unnamed>>, or
\* <<"none", FALSE>> once the spent token is gone. A missing app resolves to
\* an empty one, which holds nothing.
Dest(s0, x, from, spent, want, dropU) ==
    IF x \notin s0.apps THEN <<"none", FALSE>>
    ELSE IF from \in {"a", "b"} THEN
        IF s0.tok[x][from] = spent THEN <<want, dropU>> ELSE <<"none", FALSE>>
    ELSE IF s0.tok[x]["u"] = spent THEN
        IF want # "u" /\ s0.tok[x][want] = None THEN <<want, dropU>> ELSE <<"u", FALSE>>
    ELSE IF s0.tok[x]["a"] = spent THEN <<"a", FALSE>>
    ELSE IF s0.tok[x]["b"] = spent THEN <<"b", FALSE>>
    ELSE <<"none", FALSE>>

\* The app put_oauth2_token writes into for the name it is given:
\* refuse_if_app_missing for a name, active_app_or_create for ""
\* (mod.rs:340-346, :655-670).
PutKey(s0, name) ==
    IF name # "" THEN (IF name \in s0.apps THEN name ELSE "refused")
    ELSE IF s0.defApp = "" THEN "D" ELSE s0.defApp

WithApp(s0, k) ==
    IF k \in s0.apps THEN s0
    ELSE [s0 EXCEPT !.apps = @ \cup {k}, !.defApp = IF @ = "" THEN k ELSE @]

Put(s0, x, d, v, dropU) ==
    [s0 EXCEPT !.tok[x][d] = v, !.tok[x]["u"] = IF dropU THEN None ELSE @]

\* A write of v at x.d lands on its own login: the slot holds v's login, or
\* the write moves that login out of the unnamed slot into a free label.
Legit(s0, x, d, v, dropU) ==
    /\ x \in s0.apps
    /\ \/ s0.tok[x][d] # None /\ Lin(s0.tok[x][d]) = Lin(v)
       \/ /\ dropU
          /\ s0.tok[x][d] = None
          /\ s0.tok[x]["u"] # None
          /\ Lin(s0.tok[x]["u"]) = Lin(v)

\* P writes v at x.d (or nothing when d is "none"); judged against the disk.
PWrite(x, d, v, dropU, base) ==
    /\ st' = IF d = "none" THEN base ELSE Put(base, x, d, v, dropU)
    /\ wrongLanding' = (wrongLanding \/ (d # "none" /\ ~Legit(st, x, d, v, dropU)))

\* The app P5 and P7 write into: the one P3 resolved.
WriteApp(s0) == IF AppAtRead THEN pApp ELSE AppOf(s0)

PHoldsRL == Writer = "store" /\ pc \in {"locked", "checked", "rotated", "saved", "asking", "answered", "lookedUp"}

NeedLookup == pSlot = "u" \/ (pLin = 1 /\ ~pHasId)

\* A refresh grant sends t. A token whose earlier grant's pair was lost on
\* the way (A1) is not counted: no client can know X spent it.
Grant(t) ==
    /\ sent' = sent \cup {t}
    /\ dbl' = (dbl \/ (t \in sent /\ t \notin orphaned))

Hist == <<sent, dbl, orphaned, wrongLanding, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave, e1Late>>
PVars == <<pApp, pSlot, pSpent, pPair, pLin, pHasId, pView>>
PeerVars == <<peerActs, signedIn>>

----------------------------------------------------------------------------
(* P under Writer = "store": refresh_oauth2_token (oauth2.rs:765-873).     *)

\* P1: the login on the view P loaded is expired (oauth2.rs:770-776).
P1FindsExpired ==
    /\ Writer = "store"
    /\ pc = "start"
    /\ pc' = "expired"
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars, Hist>>

\* P2: refuse_unless_writable, then the refresh lock (oauth2.rs:780-782).
\* The peer's refresh is one action, so the lock is free here.
P2TakesRefreshLock ==
    /\ Writer = "store"
    /\ pc = "expired"
    /\ pc' = IF writable THEN "locked" ELSE "failed"
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars, Hist>>

\* P3: reload, refuse_unless_writable, stored_oauth2_user, is_expired, and
\* the app the read resolved (oauth2.rs:783-795).
P3Rereads ==
    /\ Writer = "store"
    /\ pc = "locked"
    /\ LET src == IF Variant = "noReload" THEN pView ELSE st
           x   == AppOf(src)
           s   == ReadSlot(src, x)
           t   == IF s = "none" THEN None ELSE src.tok[x][s]
       IN /\ pc' = CASE ~writable /\ Variant # "noKeepCheck" -> "failed"
                     [] s = "none"                            -> "failed"
                     [] ~Expired(t)                           -> "done_ok"
                     [] OTHER                                 -> "checked"
          /\ pApp' = x
          /\ pSlot' = s
          /\ pSpent' = t
          /\ pLin' = IF s = "none" THEN pLin ELSE Lin(t)
          /\ pView' = IF Variant = "noReloadLocked" THEN st ELSE pView
          \* P has now read every write before this one.
          /\ peerMark' = IF Variant = "noReload" THEN peerMark ELSE NoMarks
          /\ removedMark' = IF Variant = "noReload" THEN removedMark ELSE {}
          /\ gone' = IF Variant = "noReload" THEN gone ELSE {}
    /\ UNCHANGED <<st, writable, live, minted, pPair, pHasId, PeerVars,
                   sent, dbl, orphaned, wrongLanding, touched, grantUnkept, reqBeforeSave, e1Late>>

\* P4: the grant; X retires the token it was sent and mints a pair
\* (refresh_grant, oauth2.rs:677-713; sent from oauth2.rs:797-804). Also
\* H1's grant.
GrantVars == <<st, writable, pApp, pSlot, pSpent, pLin, pHasId, pView, PeerVars,
               wrongLanding, peerMark, gone, removedMark, touched, reqBeforeSave, e1Late>>

Sending == pc = "checked" \/ pc = "hookExpired"

\* Whether the store can keep the answer as the grant goes out.
UnkeptNow == ~writable /\ ~e1Late

P4Rotated ==
    /\ Sending
    /\ pSpent \in live
    /\ LET n == <<Lin(pSpent), minted + 1>>
       IN /\ live' = (live \ {pSpent}) \cup {n}
          /\ pPair' = n
    /\ minted' = minted + 1
    /\ pc' = IF pc = "hookExpired" THEN "hookRotated" ELSE "rotated"
    /\ Grant(pSpent)
    /\ grantUnkept' = (grantUnkept \/ UnkeptNow)
    /\ UNCHANGED <<orphaned, GrantVars>>

\* P4L: X acts, the answer is lost (Error::Http).
P4AnswerLost ==
    /\ Sending
    /\ pSpent \in live
    /\ live' = (live \ {pSpent}) \cup {<<Lin(pSpent), minted + 1>>}
    /\ minted' = minted + 1
    /\ pc' = "failed"
    /\ Grant(pSpent)
    /\ grantUnkept' = (grantUnkept \/ UnkeptNow)
    /\ orphaned' = orphaned \cup {pSpent}
    /\ UNCHANGED <<pPair, GrantVars>>

\* P4R: X refuses a token it retired (invalid_grant, A1).
P4Refused ==
    /\ Sending
    /\ pSpent \notin live
    /\ pc' = "failed"
    /\ Grant(pSpent)
    /\ grantUnkept' = (grantUnkept \/ UnkeptNow)
    /\ UNCHANGED <<live, minted, pPair, orphaned, GrantVars>>

\* P5: put_refreshed_oauth2_token under the store lock, by rename
\* (oauth2.rs:834-841, tokens.rs:115-188, mod.rs:752-774).
P5Saves ==
    /\ Writer = "store"
    /\ \/ pc = "rotated" /\ (Variant # "lookupFirst" \/ ~NeedLookup)
       \/ pc = "lookedUp"
    /\ IF ~writable
       THEN /\ pc' = "failed"
            /\ orphaned' = orphaned \cup {pSpent}
            /\ UNCHANGED <<st, wrongLanding>>
       ELSE /\ UNCHANGED orphaned
            /\ LET base == IF Variant = "noReloadLocked" THEN pView ELSE st
                    v    == IF Variant = "saveSpent" THEN pSpent ELSE pPair
                IN /\ IF Variant = "noMintedFrom"
                      THEN LET k == PutKey(base, IF AppPinned THEN "A" ELSE "")
                           IN IF k = "refused"
                              THEN /\ pc' = "failed"
                                   /\ UNCHANGED <<st, wrongLanding>>
                              ELSE /\ PWrite(k, pSlot, v, FALSE, WithApp(base, k))
                                   /\ pc' = IF NeedLookup THEN "saved" ELSE "done_ok"
                      ELSE LET x == WriteApp(base)
                               d == Dest(base, x, pSlot, pSpent, pSlot, FALSE)
                           IN /\ PWrite(x, d[1], v, FALSE, base)
                              /\ pc' = IF NeedLookup /\ Variant # "lookupFirst" THEN "saved" ELSE "done_ok"
    /\ UNCHANGED <<writable, live, minted, PVars, PeerVars,
                   sent, dbl, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave, e1Late>>

\* P6: /2/users/me for what the store lacks (oauth2.rs:842-846). Under
\* lookupFirst it goes out before the save.
P6AsksWhoAmI ==
    /\ Writer = "store"
    /\ \/ pc = "saved" /\ Variant # "lookupFirst"
       \/ pc = "rotated" /\ Variant = "lookupFirst" /\ NeedLookup
    /\ pc' = "asking"
    /\ reqBeforeSave' = (reqBeforeSave \/ pc = "rotated")
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars,
                   sent, dbl, orphaned, wrongLanding, peerMark, gone, removedMark, touched, grantUnkept, e1Late>>

P6Answered ==
    /\ pc = "asking"
    /\ pc' = IF Variant = "lookupFirst" THEN "lookedUp" ELSE "answered"
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars, Hist>>

\* The lookup fails: the pair stays where P5 put it (oauth2.rs:863-869).
P6Fails ==
    /\ pc = "asking"
    /\ pc' = IF Variant = "lookupFirst" THEN "lookedUp" ELSE "done_ok"
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars, Hist>>

\* P7: the answer is recorded on the pair P5 stored, keyed by the rotated
\* token; an unnamed login moves under its username while that label is
\* free (oauth2.rs:847-861). The refresh lock is released as the function
\* returns.
P7RecordsAnswer ==
    /\ Writer = "store"
    /\ pc = "answered"
    /\ IF ~writable
       THEN /\ pc' = "failed"
            /\ UNCHANGED <<st, wrongLanding>>
       ELSE LET x == WriteApp(st)
                d == Dest(st, x, pSlot, pPair, IF pSlot = "u" THEN "a" ELSE pSlot, pSlot = "u")
            IN /\ PWrite(x, d[1], pPair, d[2], st)
               /\ pc' = "done_ok"
    /\ UNCHANGED <<writable, live, minted, PVars, PeerVars, orphaned,
                   sent, dbl, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave, e1Late>>

----------------------------------------------------------------------------
(* P under Writer = "rotated" or "hook": Credentials::refresh_oauth2       *)
(* (credentials.rs:198-231) with StoreRefreshHook (hook.rs:23-111).        *)

\* H1: the in-memory credential, read from the store when the client was
\* built, is expired; the grant goes out with no lock and no re-read.
H1FindsExpired ==
    /\ Writer \in {"hook", "rotated"}
    /\ pc = "start"
    /\ pc' = "hookExpired"
    /\ pSpent' = <<1, 0>>
    /\ pSlot' = IF pView.tok["A"]["u"] = <<1, 0>> THEN "u" ELSE "a"
    /\ UNCHANGED <<st, writable, live, minted, pApp, pPair, pLin, pHasId, pView, PeerVars, Hist>>

\* The user StoreRefreshHook::on_token_refreshed writes under:
\* refresh_target_user (hook.rs:148-154).
TargetUser(s0, x) ==
    IF x \in s0.apps /\ s0.defUser[x] # "" THEN s0.defUser[x]
    ELSE IF x \in s0.apps /\ s0.tok[x]["a"] # None THEN "a"
    ELSE IF x \in s0.apps /\ s0.tok[x]["b"] # None THEN "b"
    ELSE "u"

HoldsLogin(s0, x) == x \in s0.apps /\ \E s \in Slots : s0.tok[x][s] # None

\* H2: the hook stores the pair under TokenStore::update_at (mod.rs:783-802):
\* on_token_rotated (hook.rs:68-98) under "rotated", on_token_refreshed
\* (hook.rs:43-62) under "hook". hook_app (hook.rs:137-143) names the app
\* at the write.
H2HookSaves ==
    /\ Writer \in {"hook", "rotated"}
    /\ pc = "hookRotated"
    /\ IF ~writable
       THEN /\ pc' = "failed"
            /\ orphaned' = orphaned \cup {pSpent}
            /\ UNCHANGED <<st, wrongLanding>>
       ELSE /\ UNCHANGED orphaned
            /\ LET name == IF AppPinned THEN "A" ELSE st.defApp
                IN IF Writer = "hook"
                   THEN LET k == PutKey(st, name)
                        IN IF k = "refused"
                           THEN /\ pc' = "failed"
                                /\ UNCHANGED <<st, wrongLanding>>
                           ELSE /\ PWrite(k, TargetUser(st, name), pPair, FALSE, WithApp(st, k))
                                /\ pc' = "done_ok"
                   \* Over the login holding the spent token; an app where
                   \* no login holds it refuses and changes nothing.
                   ELSE LET d == Dest(st, name, "u", pSpent, "u", FALSE)
                        IN IF d[1] # "none"
                           THEN /\ PWrite(name, d[1], pPair, FALSE, st)
                                /\ pc' = "done_ok"
                           ELSE /\ pc' = "failed"
                                /\ UNCHANGED <<st, wrongLanding>>
    /\ UNCHANGED <<writable, live, minted, PVars, PeerVars,
                   sent, dbl, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave, e1Late>>

\* P dies at any phase: a crash, a kill, or Ctrl-C (A5, A6).
Crash ==
    /\ pc \notin EndPhases
    /\ pc' = "dead"
    /\ orphaned' = IF pc \in {"rotated", "hookRotated"} THEN orphaned \cup {pSpent} ELSE orphaned
    /\ UNCHANGED <<st, writable, live, minted, PVars, PeerVars,
                   sent, dbl, wrongLanding, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave, e1Late>>

----------------------------------------------------------------------------
(* The peer. Each act is one locked update on a store that can be written, *)
(* and only the peer sets peerMark, removedMark, and touched.               *)

PeerOK(q) == /\ q \in Peers
             /\ peerActs < MaxPeer
             /\ writable
             /\ peerActs' = peerActs + 1

Gone(s0, x) == {Lin(s0.tok[x][s]) : s \in {s \in Slots : s0.tok[x][s] # None}}

PeerFrame == <<writable, pc, PVars, sent, dbl, orphaned, wrongLanding, grantUnkept, reqBeforeSave, e1Late>>

\* Q1: a sign-in under the label P refreshes (exchange_code_for_token,
\* oauth2.rs:177-285; put_answered_oauth2_token, tokens.rs:100-108). It
\* holds the refresh lock from before the code is sent until the tokens are
\* saved (oauth2.rs:188-201).
Q1SignsIn ==
    /\ PeerOK("Q1")
    /\ ~signedIn
    /\ RefreshLockHolds => ~PHoldsRL
    /\ "A" \in st.apps
    /\ LET n == <<4, minted + 1>>
           old == st.tok["A"]["a"]
       IN /\ st' = [st EXCEPT !.tok["A"]["a"] = n]
          /\ live' = live \cup {n}
          /\ peerMark' = [peerMark EXCEPT !["A"]["a"] = n]
          /\ touched' = IF old # None THEN touched \cup {Lin(old)} ELSE touched
          /\ gone' = IF old # None THEN gone \cup {Lin(old)} ELSE gone
    /\ minted' = minted + 1
    /\ signedIn' = TRUE
    /\ UNCHANGED <<removedMark, PeerFrame>>

\* Q2: clear_oauth2_token_for_app of that label (tokens.rs:697-722); the
\* app's default user still names it.
Q2Clears ==
    /\ PeerOK("Q2")
    /\ "A" \in st.apps
    /\ st.tok["A"]["a"] # None
    /\ st' = [st EXCEPT !.tok["A"]["a"] = None]
    /\ peerMark' = [peerMark EXCEPT !["A"]["a"] = NoMark]
    /\ touched' = touched \cup {Lin(st.tok["A"]["a"])}
    /\ gone' = gone \cup {Lin(st.tok["A"]["a"])}
    /\ UNCHANGED <<live, minted, signedIn, removedMark, PeerFrame>>

\* Q3: TokenStore::remove_app (mod.rs:438-448); the default moves to the
\* first app left.
Q3RemovesApp ==
    /\ PeerOK("Q3")
    /\ "A" \in st.apps
    /\ LET rest == st.apps \ {"A"}
       IN st' = [st EXCEPT !.apps = rest,
                           !.tok["A"] = [s \in Slots |-> None],
                           !.defUser["A"] = "",
                           !.defApp = IF @ # "A" THEN @
                                      ELSE IF "B" \in rest THEN "B"
                                      ELSE IF "D" \in rest THEN "D" ELSE ""]
    /\ peerMark' = [peerMark EXCEPT !["A"] = [s \in Slots |-> NoMark]]
    /\ removedMark' = removedMark \cup {"A"}
    /\ touched' = touched \cup Gone(st, "A")
    /\ gone' = gone \cup Gone(st, "A")
    /\ UNCHANGED <<live, minted, signedIn, PeerFrame>>

\* Q4: clear_all_for_app (tokens.rs:774-781).
Q4ClearsApp ==
    /\ PeerOK("Q4")
    /\ "A" \in st.apps
    /\ HoldsLogin(st, "A")
    /\ st' = [st EXCEPT !.tok["A"] = [s \in Slots |-> None]]
    /\ peerMark' = [peerMark EXCEPT !["A"] = [s \in Slots |-> NoMark]]
    /\ touched' = touched \cup Gone(st, "A")
    /\ gone' = gone \cup Gone(st, "A")
    /\ UNCHANGED <<live, minted, signedIn, removedMark, PeerFrame>>

\* Q4: the file is deleted; a missing file reloads as a fresh store
\* (load_backing_file, mod.rs:242-268).
Q4DeletesFile ==
    /\ PeerOK("Q4")
    /\ st.apps # {}
    /\ st' = [apps |-> {}, defApp |-> "", tok |-> Empty, defUser |-> [x \in Apps |-> ""]]
    /\ peerMark' = NoMarks
    /\ removedMark' = Apps
    /\ touched' = touched \cup UNION {Gone(st, x) : x \in st.apps}
    /\ gone' = gone \cup UNION {Gone(st, x) : x \in st.apps}
    /\ UNCHANGED <<live, minted, signedIn, PeerFrame>>

\* Q5: another process refreshes the same login from start to save, while
\* P holds no refresh lock, or at any time under RefreshLockHolds = FALSE.
Q5Refreshes ==
    /\ PeerOK("Q5")
    /\ RefreshLockHolds => ~PHoldsRL
    /\ "A" \in st.apps
    /\ \E s \in Slots :
        /\ st.tok["A"][s] # None
        /\ Lin(st.tok["A"][s]) = 1
        /\ Expired(st.tok["A"][s])
        /\ LET t == st.tok["A"][s]
               n == <<1, minted + 1>>
           IN /\ sent' = sent \cup {t}
              /\ dbl' = (dbl \/ (t \in sent /\ t \notin orphaned))
              /\ IF t \in live
                 THEN /\ live' = (live \ {t}) \cup {n}
                      /\ minted' = minted + 1
                      /\ st' = [st EXCEPT !.tok["A"][s] = n]
                      /\ peerMark' = [peerMark EXCEPT !["A"][s] = n]
                 ELSE UNCHANGED <<live, minted, st, peerMark>>
    /\ UNCHANGED <<writable, pc, PVars, signedIn, gone, removedMark, touched, orphaned,
                   wrongLanding, grantUnkept, reqBeforeSave, e1Late>>

\* Q6: TokenStore::set_default_user to the other login (mod.rs:573-584).
Q6SetsDefaultUser ==
    /\ PeerOK("Q6")
    /\ "A" \in st.apps
    /\ st.tok["A"]["b"] # None
    /\ st.defUser["A"] # "b"
    /\ st' = [st EXCEPT !.defUser["A"] = "b"]
    /\ UNCHANGED <<live, minted, signedIn, peerMark, gone, removedMark, touched, PeerFrame>>

\* Q7: TokenStore::set_default_app, as xr auth default does (mod.rs:455-462).
Q7SetsDefaultApp ==
    /\ PeerOK("Q7")
    /\ \E y \in {"A", "B"} :
        /\ y \in st.apps
        /\ y # st.defApp
        /\ st' = [st EXCEPT !.defApp = y]
    /\ UNCHANGED <<live, minted, signedIn, peerMark, gone, removedMark, touched, PeerFrame>>

\* E1: the store stops being one a save can write (refuse_if_load_failed,
\* refuse_unless_writable, mod.rs:900-951).
E1StoreUnwritable ==
    /\ "E1" \in Peers
    /\ writable
    /\ writable' = FALSE
    /\ e1Late' = (e1Late \/ (Writer = "store" /\ pc = "checked"))
    /\ UNCHANGED <<st, live, minted, pc, PVars, PeerVars,
                   sent, dbl, orphaned, wrongLanding, peerMark, gone, removedMark, touched, grantUnkept, reqBeforeSave>>

Done ==
    /\ pc \in EndPhases
    /\ UNCHANGED vars

Next ==
    \/ P1FindsExpired \/ P2TakesRefreshLock \/ P3Rereads
    \/ P4Rotated \/ P4AnswerLost \/ P4Refused
    \/ P5Saves \/ P6AsksWhoAmI \/ P6Answered \/ P6Fails \/ P7RecordsAnswer
    \/ H1FindsExpired \/ H2HookSaves
    \/ Crash
    \/ Q1SignsIn \/ Q2Clears \/ Q3RemovesApp \/ Q4ClearsApp \/ Q4DeletesFile
    \/ Q5Refreshes \/ Q6SetsDefaultUser \/ Q7SetsDefaultApp \/ E1StoreUnwritable
    \/ Done

Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
(* Rules.                                                                  *)

\* No refresh token is sent in two grants.
SingleSpend == ~dbl

\* A rotated pair, and a /2/users/me answer, are written only onto the
\* login they were minted from or asked under.
LandsWhereRead == ~wrongLanding

\* A login another process signed in or cleared, an app it removed, or a
\* store it emptied while the grant was out stays as that process left it.
PeerWriteStands ==
    /\ \A x \in Apps, s \in Slots :
          peerMark[x][s] # NoMark => st.tok[x][s] = peerMark[x][s]
    /\ \A x \in st.apps, s \in Slots :
          st.tok[x][s] # None => Lin(st.tok[x][s]) \notin gone
    /\ \A x \in removedMark : x \notin st.apps

\* A grant goes out only after a check made under the refresh lock found
\* the store able to keep its answer.
NoGrantWithoutKeep == ~grantUnkept

\* No other request goes out between X's answer and the save of the pair.
RotatedPairSavedFirst == ~reqBeforeSave

\* When a refresh returns success, the store holds, for that login, a
\* refresh token X still accepts, unless another process replaced or
\* cleared the login.
LiveAfterRefresh ==
    pc = "done_ok" =>
        \/ \E x \in st.apps, s \in Slots :
              st.tok[x][s] # None /\ Lin(st.tok[x][s]) = pLin /\ st.tok[x][s] \in live
        \/ pLin \in touched

=============================================================================
