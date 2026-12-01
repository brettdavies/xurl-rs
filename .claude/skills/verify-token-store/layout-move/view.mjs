// The reader's words for LayoutMove: the move of ~/.xurl into
// ~/.xurl/auth.yml, with the processes that open the store around it.

export const title = "Moving the token store into its directory";

const where = (v) => {
  if (v.x0 === "file") return "Store at ~/.xurl";
  if (v.mg?.ex && !v.ay?.ex) return "Store stranded at ~/.xurl.migrating";
  if (v.ay?.ex) return "Store at ~/.xurl/auth.yml";
  return "No store";
};

const runPhases = {
  idle: "No xr call moving it",
  waitR0: "Waiting for ~/.xurl.refresh.lock",
  waitL0: "Waiting for ~/.xurl.lock",
  locked: "Holding ~/.xurl.lock",
  finWaitR: "Waiting for the stranded file's refresh lock",
  finWait: "Waiting for the stranded file's lock",
  finHeld: "Holding the stranded file's lock",
  finMade: "Directory made, stranded file not moved in",
  moveWaitR: "Waiting for ~/.xurl.migrating.refresh.lock",
  moveWait: "Waiting for ~/.xurl.migrating.lock",
  moving: "About to rename ~/.xurl aside",
  aside: "Renamed aside, directory not made",
  dirMade: "Directory made, file not moved in",
  into: "Moved in, lock files not removed",
  sidecars: "Lock files removed, lock still held",
};

export const state = (v) => [where(v), runPhases[v.mpc] ?? v.mpc];

export const group = (v) => {
  if (v.mpc !== "idle") return "moving";
  if (v.ay?.ex) return "moved";
  if (v.mg?.ex) return "stranded";
  return "before";
};

export const colors = { before: "blue", moving: "purple", stranded: "orange", moved: "teal" };

const labels = {
  M1Starts: "an xr call starts and opens its first lock",
  MChecksStranded: "it checks for a move a crash left half done",
  M4MakesDir: "it creates ~/.xurl/ for the stranded file",
  M5FinishesMove: "it moves the stranded file into the directory",
  M3KeepsBackup: "it keeps the stranded file as .bak",
  OWritesStore: "another client writes its own ~/.xurl/auth.yml",
  M6RenamesAside: "it renames ~/.xurl to ~/.xurl.migrating",
  M7MakesDir: "it creates ~/.xurl/",
  M9PutsBack: "the directory cannot be made; the file goes back",
  M8RenamesInto: "it renames the file to ~/.xurl/auth.yml",
  M10RemovesLocks: "it removes the old lock files",
  M11Releases: "it releases ~/.xurl.lock",
  MCrash: "the xr call dies",
  Locates: "a process locates the store",
  W2OpensLock: "a writer opens the lock beside its path",
  W3Reads: "the writer takes the lock and reads the store",
  W3Saves: "the writer saves",
  RefreshStarts: "a refresh opens the refresh lock",
  RefreshRereads: "the refresh rereads the store",
  GrantAnswered: "X rotates the pair",
  GrantLost: "X rotates the pair, but the answer is lost",
  GrantRefused: "X refuses a spent refresh token",
  RefreshSaves: "the refresh saves the new pair",
  Done: "nothing more happens",
};

const takes = {
  waitR0: "it takes ~/.xurl.refresh.lock",
  waitL0: "it takes ~/.xurl.lock",
  finWaitR: "it takes the stranded file's refresh lock",
  finWait: "it takes the stranded file's lock",
  moveWaitR: "it takes ~/.xurl.migrating.refresh.lock",
  moveWait: "it takes ~/.xurl.migrating.lock",
};

export const step = (action, from, to) => {
  if (action === "MTakes") return takes[from.mpc] ?? action;
  if (action === "MChecksStranded" && to.mpc === "idle") {
    if (!to.bk?.ex || JSON.stringify(to.bk) === JSON.stringify(from.bk)) return "nothing to move; the call ends";
    return from.bk?.ex ? "it keeps the stranded file as .bak, replacing the one there" : "it keeps the stranded file as .bak";
  }
  if (action === "M1Starts" && to.mpc === "idle") return "an xr call finds nothing to move";
  if (action === "M4MakesDir" && to.mpc !== "finMade") return "a file at ~/.xurl refuses the directory; the call moves that file";
  return labels[action] ?? action;
};
