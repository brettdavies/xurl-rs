// The reader's words for StoreWriters: one process refreshing a stored OAuth2 login
// while other processes write the same store.

export const title = "Refreshing a stored OAuth2 login while other processes write the store";

const locked = "Holding the refresh lock";

const phases = {
  start: "A request needs the login",
  hookExpired: "In-code credential expired",
  hookRotated: "X rotated the pair, hook not run yet",
  expired: "Login found expired",
  locked: [locked, "Re-reading the store"],
  checked: [locked, "Store can keep a pair"],
  rotated: [locked, "X rotated the pair, not saved yet"],
  lookedUp: [locked, "Account looked up, pair not saved yet"],
  saved: [locked, "New pair saved"],
  asking: [locked, "Asking X whose account it is"],
  answered: [locked, "Account answer in"],
  done_ok: "Request goes out refreshed",
  failed: "Refresh failed",
  dead: "Process died",
};

export const state = (v) => phases[v.pc] ?? v.pc;

export const group = (v) => {
  if (["done_ok"].includes(v.pc)) return "done";
  if (["failed", "dead"].includes(v.pc)) return "stopped";
  if (v.pc === "hookRotated") return "hook";
  if (["locked", "checked", "rotated", "lookedUp", "saved", "asking", "answered"].includes(v.pc)) return "locked";
  return "before";
};

export const colors = { before: "blue", locked: "purple", hook: "pink", done: "teal", stopped: "orange" };

const labels = {
  P1FindsExpired: "the loaded login has expired",
  P2TakesRefreshLock: "the store can be written, so P takes the refresh lock",
  P3Rereads: "P re-reads the store under the lock",
  P4Rotated: "X takes the refresh token and answers with a new pair",
  P4AnswerLost: "X takes the refresh token, but the answer is lost",
  P4Refused: "X refuses a refresh token it already took",
  P5Saves: "P saves the new pair where the token it spent sits",
  P6AsksWhoAmI: "P asks X whose account the login is",
  P6Answered: "X names the account",
  P6Fails: "the lookup fails; the pair stays where it is",
  P7RecordsAnswer: "P records the answer on the pair it saved",
  H1FindsExpired: "the in-code credential has expired",
  H2HookSaves: "the hook writes the new pair into the store",
  Crash: "the process dies",
  Q1SignsIn: "another process signs in under the same name",
  Q2Clears: "another process clears that login",
  Q3RemovesApp: "another process removes the app",
  Q4ClearsApp: "another process clears every login of the app",
  Q4DeletesFile: "the store file is deleted",
  Q5Refreshes: "another process refreshes the same login",
  Q6SetsDefaultUser: "another process makes another login the default",
  Q7SetsDefaultApp: "another process makes another app the default",
  E1StoreUnwritable: "the store stops being writable",
  Done: "nothing more happens",
};

export const step = (action, from, to) => {
  if (action === "P2TakesRefreshLock" && to.pc === "failed") return "the store cannot be written; P stops before the lock";
  if (action === "P3Rereads") {
    if (to.pc === "failed") return "the store cannot keep a pair, or holds no login; P stops";
    if (to.pc === "done_ok") return "another process already refreshed; P uses its pair";
  }
  if ((action === "P5Saves" || action === "P7RecordsAnswer" || action === "H2HookSaves") && to.pc === "failed") {
    return "the save is refused";
  }
  return labels[action] ?? action;
};
