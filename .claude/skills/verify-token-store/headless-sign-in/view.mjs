// The reader's words for HeadlessSignIn: the headless sign-in, with the move of
// ~/.xurl into ~/.xurl/auth.yml around it.

export const title = "The headless sign-in across the token store's move";

const where = { D: "Store at ~/.xurl", G: "Store stranded at ~/.xurl.migrating", S: "Store at ~/.xurl/auth.yml" };
const flowAt = (v) => {
  const at = Object.entries(v.pf ?? {}).filter(([, f]) => f !== 0).map(([p, f]) => `flow ${f} beside ${p}`);
  return at.length ? at.join(", ") : "no pending flow";
};

export const state = (v) => [where[v.loc] ?? v.loc, flowAt(v)];
export const group = (v) => (v.mpc !== "idle" ? "moving" : v.loc === "S" ? "moved" : "before");
export const colors = { before: "blue", moving: "purple", moved: "teal" };

const labels = {
  MStarts: "an xr call starts the move",
  MFinishes: "it moves the stranded file into the directory",
  MFinCarries: "it carries the pending files across",
  MRenamesAside: "it renames ~/.xurl to ~/.xurl.migrating",
  MMakesDir: "it creates ~/.xurl/",
  MPutsBack: "the directory cannot be made; the file goes back",
  MRenamesInto: "it renames the file to ~/.xurl/auth.yml",
  MCarries: "it carries ~/.xurl.pending across",
  MReleases: "it releases its locks",
  MCrash: "the moving xr call dies",
  XrCarriesLeftover: "an xr call carries a leftover pending file",
  S1Locates: "step 1 locates the store",
  S1Checks: "step 1 checks the store keeps tokens",
  S1Saves: "step 1 saves the flow beside the store",
  Consents: "the user consents in the browser",
  Expires: "a flow's 15 minutes pass",
  S2Locates: "step 2 locates the store, with a redirect URL",
  S2Loads: "step 2 reads the pending flow",
  S2DeletesExpired: "step 2 deletes the expired flow",
  S2Checks: "step 2 checks the client id and the URL's state",
  S2Sends: "step 2 checks the store keeps tokens and sends the code",
  S2Saves: "step 2 stores the tokens",
  S2Promotes: "step 2 makes its app the default if the default has no credentials",
  S2Deletes: "step 2 deletes the pending file",
};
export const step = (action) => labels[action] ?? action;
