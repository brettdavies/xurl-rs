//! CLI definition — clap derive with subcommands.
//!
//! Mirrors the Go cobra command tree: root (raw mode) + shortcuts +
//! auth/media/webhook/version subcommands.

pub mod accepted_auth;
mod argv_refusal;
mod classify;
pub mod commands;
mod conflict_source;
pub(crate) mod credential_step;
mod failure;
pub mod hints;
mod misplaced_flags;
pub mod rerun;
pub mod runner;
pub mod settings;
pub(crate) mod shutdown;

pub use runner::{run, run_argv, run_with_store_path};

use clap::builder::FalseyValueParser;
use clap::{ArgGroup, Parser, Subcommand, ValueEnum};

use crate::cli::commands::schema::SchemaPointers;

pub mod env;
pub mod envelope;
pub mod families;
pub mod family_help;
pub mod output;
pub mod panic_hook;
pub mod parse;
#[cfg(test)]
mod parse_tests;
mod reparse;
mod retired_verbs;
pub mod skill_install;

pub use families::articles::ArticlesCommands;
use families::auth::AUTH_HELP;
pub use families::auth::{AppCommands, AuthCommands, RedirectUriCommands};
pub use families::bookmark_folders::BookmarkFoldersCommands;
pub use families::broadcasts::{
    BroadcastChatCommands, BroadcastCohostsCommands, BroadcastsCommands, ModeratorsCommands,
    MutesCommands, ScheduledBroadcastsCommands, SourcesCommands,
};
pub(crate) use families::calls::SCHEDULED_CALLS_PAGE_SIZE;
pub use families::calls::{
    CallAnswer, CallDetailsArgs, CallScope, CallsCommands, OccurrenceArgs, ScheduledCallsCommands,
};
pub use families::communities::CommunitiesCommands;
pub use families::conversations::{ConversationsCommands, DmEventsCommands};
pub use families::drafts::DraftsCommands;
pub use families::lists::{ListMembersCommands, ListsCommands};
use families::media::MEDIA_HELP;
pub use families::media::{MediaCommands, ProcessingWait, SubtitlesCommands};
pub use families::news::NewsCommands;
pub use families::notes::NotesCommands;
pub use families::skill::SkillCmd;
pub use families::spaces::SpacesCommands;
pub use families::stream::{StreamCommands, StreamRulesCommands};
pub use families::trends::TrendsCommands;
use families::usage::USAGE_HELP;
pub use families::usage::UsageCommands;
pub use families::webhooks::{
    SigningSecret, WebhookStreamLinksCommands, WebhookSubscriptionsCommands, WebhooksCommands,
};
pub use output::OutputFormat;
pub use skill_install::SkillHost;

/// Color output choice. Honored by `OutputConfig` together with `NO_COLOR`
/// and TTY detection.
#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq, Default)]
#[value(rename_all = "lower")]
pub enum ColorChoice {
    /// Enable color when stderr is a TTY and `NO_COLOR` is unset.
    #[default]
    Auto,
    /// Always emit ANSI color escapes (still suppressed by `NO_COLOR`).
    Always,
    /// Never emit ANSI color escapes.
    Never,
}

/// Root `--help` appendix listing the agentic-flag matrix, env-var
/// equivalents, exit-code contract, and TTY-aware auto-quiet behavior.
///
/// Every env var the binary reads at the root level appears here so agents
/// can discover the agentic surface from `xr --help` alone (corpus doc:
/// `cli-env-vars-must-appear-in-help-2026-04-20.md`). The skill hosts'
/// config- and base-directory lines are generated from the skill manifest by
/// `build.rs`.
const ROOT_HELP: &str = concat!(
    "\
Examples:
  Authenticate (browser):
    xr auth oauth2
  Authenticate (headless / SSH / container):
    xr auth oauth2 --no-browser --step 1
  Post a status update (text vs JSON):
    xr post \"Hello world\"
    xr post \"Hello world\" --output json
  Search recent posts with env-var precedence:
    XURL_OUTPUT=json xr search \"rustlang\" -n 25
  Browse the full curated gallery:
    xr examples

ENVIRONMENT VARIABLES:
  XURL_OUTPUT            Output format: text, json, jsonl, ndjson, yaml, csv, tsv (same as --output)
  XURL_CURSOR            Pagination cursor / page token (same as --cursor)
  XURL_AFTER             Page token, one setting with XURL_CURSOR (same as --after)
  XURL_QUIET             Suppress non-essential output (same as --quiet)
  XURL_NO_INTERACTIVE    Fail instead of prompting (same as --no-interactive)
  XURL_TIMEOUT           Network timeout in seconds (same as --timeout)
  XURL_WAIT_ON_RATE_LIMIT  Wait out a rate limit and retry once (same as --wait-on-rate-limit)
  XURL_RATE_LIMIT_MAX_WAIT Longest rate-limit wait in seconds (same as --rate-limit-max-wait)
  XURL_COLOR             Color control: auto, always, never (same as --color)
  XURL_VERBOSE           Request/response lines and legacy-vocabulary notes (same as -v/--verbose)
  XURL_APP               Override default app (same as --app)
  XURL_JSON              Shorthand for XURL_OUTPUT=json (same as --json)
  XURL_JSONL             Shorthand for XURL_OUTPUT=jsonl (same as --jsonl)
  XURL_NO_BROWSER        Skip browser-open on `auth oauth2` (same as --no-browser)
  XURL_TOKEN_STORE       Token-store file to use instead of ~/.xurl/auth.yml (OAuth2 pending state sits beside it)
  XURL_SKILL_HOME        Directory ~ means in skill install destinations; wins over HOME
  XURL_RATES_URL         Where the X API rate card is fetched from; off fetches nothing
",
    include_str!(concat!(env!("OUT_DIR"), "/skill_env_help.txt")),
    "  XURL_BEARER_TOKEN      App-only bearer token; wins over the bearer stored for the active app
  CLIENT_ID              OAuth2 client ID; wins over the active app's stored value
  CLIENT_SECRET          OAuth2 client secret; wins over the active app's stored value
  REDIRECT_URI           OAuth2 redirect URI override for the active app
  AUTH_URL               OAuth2 authorization endpoint override
  TOKEN_URL              OAuth2 token exchange endpoint override
  API_BASE_URL           API origin every request is built against
  INFO_URL               User-info endpoint override; derived from API_BASE_URL when unset

A typed flag wins over its env var. --output, --json, and --jsonl outrank
XURL_OUTPUT, XURL_JSON, and XURL_JSONL; --cursor and --after outrank
XURL_CURSOR and XURL_AFTER; and of several typed, the last wins. Two env
vars for one setting are refused, as is an env var beside a typed flag it
conflicts with (XURL_PAGE with --cursor). XURL_JSON=0 counts as unset.
NO_COLOR=1 always wins over --color/XURL_COLOR (https://no-color.org).
--no-pager is a documented no-op so agents can pass it unconditionally; xr
never invokes $PAGER.

INPUT FROM STDIN:
  Subcommands that accept JSON input (currently `xr validate`) read from
  stdin when no file argument is given or when `-` is passed as the path.
  This matches the standard CLI convention for piping data:
    cat post.json | xr validate --schema post --output json
    cat post.json | xr validate - --schema post --output json

EXIT CODES:
  0    success
  1    general error
  2    invalid arguments or auth-method mismatch
  3    rate-limited (HTTP 429)
  4    not found (HTTP 404)
  5    network error
  77   authentication required

TTY behavior:
  When stdout is not a TTY, color output is auto-stripped (unless
  --color always is set) and human-only banners are suppressed, so piping
  to jaq or redirecting to a file produces clean machine-readable output
  without any extra flags.
"
);

/// `xr post` examples — text + JSON paired, plus a reply variant and a
/// media-attached form.
const POST_HELP: &str = "\
Examples:
  Post a status update (text):
    xr post \"Hello world\"
  Post the same update (machine-readable JSON envelope):
    xr post \"Hello world\" --output json
  Post with media (run `xr media upload` first to get an ID):
    xr post \"Look at this\" --media-id 1234567890 --output json
  Post a clip of another post's video (the post needs exactly one video, over 2 minutes):
    xr post \"Worth watching\" --clip 1585341984679469056 --clip-start 30 --clip-end 60 --output json
  Post quietly (suppress human-readable banners):
    xr post \"Ship it\" --quiet --output json
";

/// `xr reply` examples — anchor by post ID, paired text + JSON.
const REPLY_HELP: &str = "\
Examples:
  Reply to a post by ID:
    xr reply 1585341984679469056 \"Congrats!\"
  Reply with JSON output for scripting:
    xr reply 1585341984679469056 \"Congrats!\" --output json
  Reply to a post URL (xr accepts either):
    xr reply https://x.com/elonmusk/status/1585341984679469056 \"Nice thread.\"
  Reply with a media attachment:
    xr reply 1585341984679469056 \"Here's a photo\" --media-id 222 --output json
";

/// `xr quote` examples — paired text + JSON.
const QUOTE_HELP: &str = "\
Examples:
  Quote-post by ID:
    xr quote 1585341984679469056 \"Worth a read.\"
  Quote-post with JSON envelope:
    xr quote 1585341984679469056 \"Worth a read.\" --output json
  Quote-post from a URL:
    xr quote https://x.com/elonmusk/status/1585341984679469056 \"Thread.\"
";

/// `xr delete` examples — destructive op; advertise non-interactive shape.
const DELETE_HELP: &str = "\
Examples:
  Delete a post by ID (text):
    xr delete 1585341984679469056
  Delete with JSON envelope:
    xr delete 1585341984679469056 --output json
  Delete in a non-interactive context (CI, agent); --force confirms it:
    xr delete 1585341984679469056 --force --no-interactive --output json
";

/// `xr read` examples — paired text + JSON, plus a pipe-to-jaq invocation.
const READ_HELP: &str = "\
Examples:
  Read a post (text):
    xr read 1585341984679469056
  Read a post (JSON):
    xr read 1585341984679469056 --output json
  Read a post URL:
    xr read https://x.com/elonmusk/status/1585341984679469056 --output json
  Extract a single field via jaq:
    xr read 1585341984679469056 --output json | jaq '.data.text'
";

/// The most search pages `xr thread` reads in one run.
pub(crate) const MAX_THREAD_PAGES: u32 = 25;

/// `xr thread` examples: a post URL as a browser shows it.
const THREAD_HELP: &str = "\
Examples:
  The conversation a post belongs to, from its URL:
    xr thread https://x.com/XDevelopers/status/1346889436626259968
  With each author's handle:
    xr thread 1346889436626259968 --authors
  What it could cost, before reading it:
    xr thread 1346889436626259968 --dry-run
  The ids of the posts in the tree, one per line:
    xr thread 1346889436626259968 --output json | jaq -r '.data[].id'
  Replies come from the last 7 days.
";

/// `xr search` examples — text + JSON, env-var override, JSONL pipeline.
const SEARCH_HELP: &str = "\
Examples:
  Search recent posts (text):
    xr search \"rustlang\"
  Search with 25 results, JSON envelope:
    xr search \"rustlang\" -n 25 --output json
  Demonstrate env-var precedence (XURL_OUTPUT == --output):
    XURL_OUTPUT=json xr search \"rustlang\"
  The id of each result, one per line:
    xr search \"rustlang\" --output json | jaq -r '.data[]?.id'
";

/// `xr whoami` examples — paired text + JSON.
const WHOAMI_HELP: &str = "\
Examples:
  Show your profile (text):
    xr whoami
  Same, as a JSON envelope:
    xr whoami --output json
  Act as a specific authenticated user (multi-account):
    xr whoami --username alice --output json
  Your id, username, and name from the store, with no request:
    xr whoami --cached
";

/// `xr user` examples — paired text + JSON.
const USER_HELP: &str = "\
Examples:
  Look up a user by handle (text):
    xr user elonmusk
  Same, as JSON:
    xr user elonmusk --output json
  Use the @ prefix (xr accepts either):
    xr user @elonmusk --output json
";

/// `xr timeline` examples — paired text + JSON, plus JSONL pipeline.
const TIMELINE_HELP: &str = "\
Examples:
  Home timeline (last 10, text):
    xr timeline
  Home timeline (50 results, JSON envelope):
    xr timeline -n 50 --output json
  The id of each post, one per line:
    xr timeline -n 100 --output json | jaq -r '.data[]?.id'
";

/// `xr mentions` examples — paired text + JSON.
const MENTIONS_HELP: &str = "\
Examples:
  Your mentions (text):
    xr mentions
  Last 25, JSON envelope:
    xr mentions -n 25 --output json
  The id of each mention, one per line:
    xr mentions -n 100 --output json | jaq -r '.data[]?.id'
";

/// `xr analytics` examples — paired text + JSON, JSONL pipeline.
const ANALYTICS_HELP: &str = "\
Examples:
  Impressions and engagement for a post over one day (text):
    xr analytics 1585341984679469056 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z
  Two posts per day over a week, JSON envelope:
    xr analytics 1585341984679469056 1346889436626259968 --start 2026-10-01T00:00:00Z --end 2026-10-08T00:00:00Z --granularity daily --output json
  The impressions of each post, one per line:
    xr analytics 1585341984679469056 --start 2026-10-01T00:00:00Z --end 2026-10-02T00:00:00Z --output json | jaq -r '.data[]? | \"\\(.id) \\(.impressions)\"'
";

/// `xr search-counts` examples — paired text + JSON, JSONL pipeline.
const SEARCH_COUNTS_HELP: &str = "\
Examples:
  Posts matching a query per hour over the last seven days (text):
    xr search-counts \"from:XDevelopers\"
  Per day, JSON envelope:
    xr search-counts rustlang --granularity day --output json
  One window, the total alone:
    xr search-counts rustlang --start 2026-10-25T00:00:00Z --end 2026-10-26T00:00:00Z --output json | jaq '.meta.total_post_count'
";

/// `xr search-users` examples — paired text + JSON, JSONL pipeline.
const SEARCH_USERS_HELP: &str = "\
Examples:
  Find accounts by keyword (text):
    xr search-users \"rust lang\"
  50 results, JSON envelope:
    xr search-users rust -n 50 --output json
  The handle of each, one per line:
    xr search-users rust --output json | jaq -r '.data[]?.username'
";

/// `xr user-posts` examples — paired text + JSON, JSONL pipeline.
const USER_POSTS_HELP: &str = "\
Examples:
  A user's posts, newest first (text):
    xr user-posts @XDevelopers
  100 results, JSON envelope:
    xr user-posts @XDevelopers -n 100 --output json
  The text of each post, one per line:
    xr user-posts @XDevelopers --output json | jaq -r '.data[]?.text'
";

/// `xr users` examples — paired text + JSON, JSONL pipeline.
const USERS_HELP: &str = "\
Examples:
  Look up several accounts by handle in one request (text):
    xr users @XDevelopers @jack
  By numeric id, JSON envelope:
    xr users 2244994945 12 --output json
  The handle of each, one per line:
    xr users 2244994945 12 --output json | jaq -r '.data[]?.username'
  Every argument is a handle or every one an id; X answers each form from its own endpoint.
";

/// `xr posts` examples — paired text + JSON, JSONL pipeline.
const POSTS_HELP: &str = "\
Examples:
  Read several posts in one request (text):
    xr posts 1585341984679469056 1346889436626259968
  Ids and post URLs mixed, JSON envelope:
    xr posts 1585341984679469056 https://x.com/alice/status/1346889436626259968 --output json
  The text of each post, one per line:
    xr posts 1585341984679469056 1346889436626259968 --output json | jaq -r '.data[]?.text'
  The ids X could not return are under errors, beside the posts it could.
";

/// `xr likers` examples — paired text + JSON, JSONL pipeline.
const LIKERS_HELP: &str = "\
Examples:
  Who liked a post (text):
    xr likers 1585341984679469056
  100 results, JSON envelope:
    xr likers 1585341984679469056 -n 100 --output json
  The handle of each, one per line:
    xr likers 1585341984679469056 --output json | jaq -r '.data[]?.username'
";

/// `xr reposters` examples — paired text + JSON, JSONL pipeline.
const REPOSTERS_HELP: &str = "\
Examples:
  Who reposted a post (text):
    xr reposters 1585341984679469056
  100 results, JSON envelope:
    xr reposters https://x.com/alice/status/1585341984679469056 -n 100 --output json
  The handle of each, one per line:
    xr reposters 1585341984679469056 --output json | jaq -r '.data[]?.username'
";

/// `xr quotes` examples — paired text + JSON, JSONL pipeline.
const QUOTES_HELP: &str = "\
Examples:
  Posts that quote a post (text):
    xr quotes 1585341984679469056
  100 results, JSON envelope:
    xr quotes 1585341984679469056 -n 100 --output json
  The id of each quote, one per line:
    xr quotes 1585341984679469056 --output json | jaq -r '.data[]?.id'
";

/// `xr like` examples — paired text + JSON.
const LIKE_HELP: &str = "\
Examples:
  Like a post (text):
    xr like 1585341984679469056
  Like a post (JSON envelope):
    xr like 1585341984679469056 --output json
  Idempotent: re-liking is a server-side no-op.
";

/// `xr unlike` examples — paired text + JSON.
const UNLIKE_HELP: &str = "\
Examples:
  Unlike a post (text):
    xr unlike 1585341984679469056
  Unlike (JSON envelope):
    xr unlike 1585341984679469056 --output json
";

/// `xr hide` examples — paired text + JSON.
const HIDE_HELP: &str = "\
Examples:
  Hide a reply to your post (text):
    xr hide 1585341984679469056
  Hide a reply by its URL (JSON envelope):
    xr hide https://x.com/alice/status/1585341984679469056 --output json
  Only the author of the post replied to can hide a reply.
";

/// `xr unhide` examples — paired text + JSON.
const UNHIDE_HELP: &str = "\
Examples:
  Show a hidden reply again (text):
    xr unhide 1585341984679469056
  Show a hidden reply again (JSON envelope):
    xr unhide 1585341984679469056 --output json
";

/// `xr repost` examples — paired text + JSON.
const REPOST_HELP: &str = "\
Examples:
  Repost a post (text):
    xr repost 1585341984679469056
  Repost (JSON envelope):
    xr repost 1585341984679469056 --output json
";

/// `xr unrepost` examples — paired text + JSON.
const UNREPOST_HELP: &str = "\
Examples:
  Undo a repost (text):
    xr unrepost 1585341984679469056
  Undo a repost (JSON envelope):
    xr unrepost 1585341984679469056 --output json
";

/// `xr bookmark` examples — paired text + JSON.
const BOOKMARK_HELP: &str = "\
Examples:
  Bookmark a post (text):
    xr bookmark 1585341984679469056
  Bookmark (JSON envelope):
    xr bookmark 1585341984679469056 --output json
";

/// `xr unbookmark` examples — paired text + JSON.
const UNBOOKMARK_HELP: &str = "\
Examples:
  Remove a bookmark (text):
    xr unbookmark 1585341984679469056
  Remove a bookmark (JSON envelope):
    xr unbookmark 1585341984679469056 --output json
";

/// `xr bookmarks` examples — paired text + JSON, JSONL pipeline.
const BOOKMARKS_HELP: &str = "\
Examples:
  List your bookmarks (text):
    xr bookmarks
  100 results, JSON envelope:
    xr bookmarks -n 100 --output json
  The id of each bookmark, one per line:
    xr bookmarks -n 100 --output json | jaq -r '.data[]?.id'
";

/// `xr likes` examples — paired text + JSON, JSONL pipeline.
const LIKES_HELP: &str = "\
Examples:
  List your liked posts (text):
    xr likes
  100 results, JSON envelope:
    xr likes -n 100 --output json
  The id of each liked post, one per line:
    xr likes -n 100 --output json | jaq -r '.data[]?.id'
";

/// `xr follow` examples — paired text + JSON.
const FOLLOW_HELP: &str = "\
Examples:
  Follow a user (text):
    xr follow @elonmusk
  Follow (JSON envelope):
    xr follow @elonmusk --output json
  Without the @ prefix:
    xr follow elonmusk --output json
";

/// `xr unfollow` examples — paired text + JSON.
const UNFOLLOW_HELP: &str = "\
Examples:
  Unfollow a user (text):
    xr unfollow @elonmusk
  Unfollow (JSON envelope):
    xr unfollow @elonmusk --output json
";

/// `xr following` examples — paired text + JSON, `--of` for another user.
const FOLLOWING_HELP: &str = "\
Examples:
  Users you follow (text):
    xr following
  100 results, JSON envelope:
    xr following -n 100 --output json
  Who someone else follows:
    xr following --of @elonmusk --output json
";

/// `xr followers` examples — paired text + JSON, `--of` for another user.
const FOLLOWERS_HELP: &str = "\
Examples:
  Your followers (text):
    xr followers
  100 results, JSON envelope:
    xr followers -n 100 --output json
  Someone else's followers:
    xr followers --of @elonmusk --output json
";

/// `xr mute` examples — paired text + JSON.
const MUTE_HELP: &str = "\
Examples:
  Mute a user (text):
    xr mute @noisy
  Mute (JSON envelope):
    xr mute @noisy --output json
";

/// `xr unmute` examples — paired text + JSON.
const UNMUTE_HELP: &str = "\
Examples:
  Unmute a user (text):
    xr unmute @noisy
  Unmute (JSON envelope):
    xr unmute @noisy --output json
";

/// `xr muted` examples — paired text + JSON.
const MUTED_HELP: &str = "\
Examples:
  List the users you have muted (text):
    xr muted
  First 100, as JSON Lines:
    xr muted -n 100 --output jsonl
";

/// `xr block` examples — paired text + JSON.
const BLOCK_HELP: &str = "\
Examples:
  Block a user (text):
    xr block @spammer
  Block (JSON envelope):
    xr block @spammer --output json
  Blocking also removes any follow between you and them, both ways; unblocking does not restore it.
";

/// `xr unblock` examples — paired text + JSON.
const UNBLOCK_HELP: &str = "\
Examples:
  Unblock a user (text):
    xr unblock @spammer
  Unblock (JSON envelope):
    xr unblock @spammer --output json
  Unblocking does not restore a follow the block removed.
";

/// `xr blocked` examples — paired text + JSON.
const BLOCKED_HELP: &str = "\
Examples:
  List the users you have blocked (text):
    xr blocked
  First 100, as JSON Lines:
    xr blocked -n 100 --output jsonl
";

/// `xr dm` examples — paired text + JSON.
const DM_HELP: &str = "\
Examples:
  Send a DM (text):
    xr dm @recipient \"Hello\"
  Send a DM (JSON envelope):
    xr dm @recipient \"Hello\" --output json
  Without the @ prefix:
    xr dm recipient \"Hi\" --output json
";

/// `xr dms` examples — paired text + JSON, JSONL pipeline.
const DMS_HELP: &str = "\
Examples:
  List recent DM events (text):
    xr dms
  50 results, JSON envelope:
    xr dms -n 50 --output json
  The id of each event, one per line:
    xr dms -n 100 --output json | jaq -r '.data[]?.id'
";

/// `xr dm-block` examples — paired text + JSON.
const DM_BLOCK_HELP: &str = "\
Examples:
  Stop someone sending you direct messages (text):
    xr dm-block @spammer
  Block (JSON envelope):
    xr dm-block @spammer --output json
  Blocks direct messages only; xr block blocks the account.
";

/// `xr dm-unblock` examples — paired text + JSON.
const DM_UNBLOCK_HELP: &str = "\
Examples:
  Let someone send you direct messages again (text):
    xr dm-unblock @friend
  Unblock (JSON envelope):
    xr dm-unblock @friend --output json
";

/// `xr schema` examples — paired text + JSON, list, all.
const SCHEMA_HELP: &str = "\
Examples:
  A command's schema, named by the words you run it with:
    xr schema post --output json
    xr schema webhooks subscriptions count --output json
  Then filter that command's output by the fields it names:
    xr schema search
    xr search \"from:jack\" --output json | jaq -r '.data[].text'
  One field, by a dot path into data (through arrays and nullable values):
    xr schema post --path public_metrics
  The complete schema, wrapper and all, as committed under schema/responses/:
    xr schema post --full --output json
  The wrapper every typed command shares (includes, meta, errors):
    xr schema --common
    xr schema --common --path includes.users
  List every command with a schema (text, or one record per command):
    xr schema --list
    xr schema --list --output json
  Every schema as one JSON document:
    xr schema --all --output json
  The output envelope every command prints:
    xr schema --envelope --output json
";

/// `xr completions` examples.
const COMPLETIONS_HELP: &str = "\
Examples:
  Bash:
    xr completions bash > ~/.bash_completion.d/xr
  Zsh:
    xr completions zsh > ~/.zfunc/_xr
  Fish:
    xr completions fish > ~/.config/fish/completions/xr.fish
";

/// `xr version` examples.
const VERSION_HELP: &str = "\
Examples:
  Print the binary version (text):
    xr version
  Same, JSON-friendly via the top-level flag:
    xr --version
";

/// `xr validate` — JSON-shape validation against bundled response schemas.
const VALIDATE_HELP: &str = "\
Examples:
  Read JSON from stdin (no file argument):
    cat post.json | xr validate --output json
  Same, written as `xr validate -` for explicit stdin:
    cat post.json | xr validate - --schema post --output json
  Validate a file against a specific schema:
    xr validate posts.json --schema posts --output json
  Validate the canonical xurl error envelope:
    echo '{\"status\":\"error\",\"reason\":\"x\",\"exit_code\":1,\"message\":\"y\"}' | xr validate --schema envelope --output json
";

/// `xr examples` advertises itself — paired text + JSON for the top-level
/// flag round-trip.
const EXAMPLES_HELP: &str = "\
Examples:
  Print the full curated gallery:
    xr examples
  Discover env-var precedence and exit codes:
    xr --help
  Browse a single command's curated examples:
    xr post --help
";

/// The heading every global flag sits under. clap copies a global flag into
/// each subcommand at the place it holds on the root, so without a heading of
/// its own it lands between that command's options.
const GLOBAL_OPTIONS: &str = "Global Options";

/// Auth-enabled curl-like interface for the X API.
#[derive(Parser, Debug)]
#[command(
    schema_pointers(),
    name = "xr",
    about = "Auth enabled curl-like interface for the X API",
    long_about = r#"A command-line tool for making authenticated requests to the X API.

Shortcut commands (agent-friendly):
  xr post "Hello world!"                        Post to X
  xr reply 1585341984679469056 "Nice!"                   Reply to a post
  xr read 1585341984679469056                             Read a post
  xr search "golang" -n 20                       Search posts
  xr whoami                                      Show your profile
  xr like 1585341984679469056                             Like a post
  xr repost 1585341984679469056                           Repost
  xr follow @user                                Follow a user
  xr dm @user "Hey!"                             Send a DM
  xr timeline                                    Home timeline
  xr mentions                                    Your mentions

Raw API access (curl-style):
  basic requests        xr /2/users/me
                        xr -X POST /2/tweets -d '{"text":"Hello world!"}'
                        xr -H "Content-Type: application/json" /2/tweets
  authentication        xr --auth oauth2 /2/users/me
                        xr --auth oauth1 /2/users/me
                        xr --auth app /2/users/me
  media and streaming   xr media upload path/to/video.mp4
                        xr /2/tweets/search/stream --auth app
                        xr -s /2/users/me

Multi-app management:
  xr auth apps add my-app --client-id ... --client-secret-file ...
  xr auth apps list
  xr auth default                                # interactive picker
  xr auth default my-app                         # set by name
  xr --app my-app /2/users/me                    # per-request override

Shell completions:
  xr completions bash > ~/.bash_completion.d/xr
  xr completions zsh > ~/.zfunc/_xr
  xr completions fish > ~/.config/fish/completions/xr.fish

Run 'xr --help' to see all available commands."#,
    after_help = ROOT_HELP,
    version,
    mut_subcommands(accepted_auth::annotate)
)]
pub struct Cli {
    /// HTTP method (GET by default)
    #[arg(short = 'X', long = "method", global = false)]
    pub method: Option<String>,

    /// Request headers
    #[arg(short = 'H', long = "header")]
    pub headers: Vec<String>,

    /// Request body data
    #[arg(short = 'd', long = "data")]
    pub data: Option<String>,

    #[arg(long = "auth", help = accepted_auth::every_scheme_help())]
    pub auth_type: Option<String>,

    /// `OAuth2` login to send the request as, by the name it is stored under: its username, or the
    /// name given to `xr auth oauth2`
    #[arg(short = 'u', long = "username")]
    pub username: Option<String>,

    /// Print request and response lines, and a note for each key X sent in its legacy post
    /// vocabulary
    #[arg(
        short = 'v',
        long = "verbose",
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_VERBOSE",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub verbose: bool,

    /// Add trace header to request
    #[arg(short = 't', long = "trace")]
    pub trace: bool,

    /// Force streaming mode
    #[arg(short = 's', long = "stream")]
    pub stream: bool,

    /// File to upload (for multipart requests)
    #[arg(short = 'F', long = "file")]
    pub file: Option<String>,

    /// Use a specific registered app (overrides default). A name the store
    /// does not hold is refused.
    #[arg(long = "app", global = true, help_heading = GLOBAL_OPTIONS, env = "XURL_APP")]
    pub app: Option<String>,

    /// Output format. text (default), json, jsonl, ndjson (alias of jsonl),
    /// yaml (alias `yml`), csv, tsv. Any other value (toml, xml) is refused
    /// at exit 2 with a JSON envelope whose reason is `invalid-args`.
    ///
    /// Read from `XURL_OUTPUT` only when no `--output`, `--json`, or `--jsonl`
    /// is typed.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        default_value = "text",
        value_enum,
        overrides_with_all = ["output", "json", "jsonl"],
        help = "Output format. text (default), json, jsonl, ndjson (alias of jsonl), yaml (alias `yml`), csv, tsv. Any other value (toml, xml) is refused at exit 2 with a JSON envelope whose reason is `invalid-args` [env: XURL_OUTPUT]",
        long_help = "Output format. text (default), json, jsonl, ndjson (alias of jsonl), yaml (alias `yml`), csv, tsv. Any other value (toml, xml) is refused at exit 2 with a JSON envelope whose reason is `invalid-args`\n\nRead from XURL_OUTPUT only when no --output, --json, or --jsonl is typed.\n\n[env: XURL_OUTPUT]",
    )]
    pub output: OutputFormat,

    /// Shorthand for `--output json`.
    ///
    /// Read from `XURL_JSON` only when no `--output`, `--json`, or `--jsonl`
    /// is typed; `XURL_JSON=0` is unset.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        overrides_with_all = ["output", "json", "jsonl"],
        value_parser = clap::builder::FalseyValueParser::new(),
        action = clap::ArgAction::SetTrue,
        help = "Shorthand for `--output json` [env: XURL_JSON]",
        long_help = "Shorthand for `--output json`\n\nRead from XURL_JSON only when no --output, --json, or --jsonl is typed; XURL_JSON=0 is unset.\n\n[env: XURL_JSON]",
    )]
    pub json: bool,

    /// Shorthand for `--output jsonl`.
    ///
    /// Read from `XURL_JSONL` only when no `--output`, `--json`, or `--jsonl`
    /// is typed; `XURL_JSONL=0` is unset.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        overrides_with_all = ["output", "json", "jsonl"],
        value_parser = clap::builder::FalseyValueParser::new(),
        action = clap::ArgAction::SetTrue,
        help = "Shorthand for `--output jsonl` [env: XURL_JSONL]",
        long_help = "Shorthand for `--output jsonl`\n\nRead from XURL_JSONL only when no --output, --json, or --jsonl is typed; XURL_JSONL=0 is unset.\n\n[env: XURL_JSONL]",
    )]
    pub jsonl: bool,

    /// Emit unstyled, compact output. Strips ANSI in text mode; prints
    /// `json` output on one line, as `jsonl` and `ndjson` always are.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_RAW",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub raw: bool,

    /// Documented no-op. `xr` writes directly to stdout and never invokes
    /// `$PAGER`; this flag is advertised so agents can pass `--no-pager`
    /// unconditionally without xr rejecting it.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_NO_PAGER",
        value_parser = FalseyValueParser::new(),
        action = clap::ArgAction::SetTrue,
    )]
    pub no_pager: bool,

    /// Suppress all non-essential output (errors still go to stderr)
    #[arg(
        long,
        short = 'q',
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_QUIET",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub quiet: bool,

    /// Disable interactive prompts; fail with error instead
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_NO_INTERACTIVE",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub no_interactive: bool,

    /// Request timeout in seconds
    #[arg(long, global = true, help_heading = GLOBAL_OPTIONS, default_value = "30", env = "XURL_TIMEOUT")]
    pub timeout: u64,

    /// Wait out a rate limit and retry once, instead of failing with `rate-limited`
    ///
    /// Applies when X answers 429 and that response names its reset, and the
    /// wait fits `--rate-limit-max-wait`. A longer wait, or a 429 that names
    /// no reset, fails at once as it does without this flag, and the second
    /// response is final whatever it is.
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_WAIT_ON_RATE_LIMIT",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub wait_on_rate_limit: bool,

    /// Longest `--wait-on-rate-limit` waits before its retry, in seconds
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        value_name = "SECS",
        default_value = "60",
        env = "XURL_RATE_LIMIT_MAX_WAIT"
    )]
    pub rate_limit_max_wait: u64,

    /// Colorize output: auto (TTY-aware), always, or never
    #[arg(
        long,
        global = true, help_heading = GLOBAL_OPTIONS,
        value_enum,
        default_value_t = ColorChoice::Auto,
        env = "XURL_COLOR"
    )]
    pub color: ColorChoice,

    /// Check inputs and credentials offline, and send nothing.
    ///
    /// No request is sent and no stored credential changes, whichever command
    /// the flag is on: a write, a read, or a raw request with any method. The
    /// answer says whether the inputs are valid and whether a stored
    /// credential serves each request the command would send:
    /// `would_succeed`, with `reason` when it is false. `auth` names the
    /// app and the scheme the request would go out under, and for an
    /// `OAuth2` login the user and whether the token has expired. Whether X
    /// still accepts that credential is not checked. The flag outranks
    /// `--force` and the confirmation a destructive command asks for, and
    /// `confirmation_required` marks a run that would stop to ask. `cost`
    /// quotes the most the requests could bill, from the cached rate card.
    /// A structured `--output` prints the dry-run envelope on stdout; text
    /// output prints the same context without the envelope's own keys.
    #[arg(
        long = "dry-run",
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_DRY_RUN",
        value_parser = FalseyValueParser::new(),
        num_args = 0..=1,
        default_value_t = false,
        default_missing_value = "true",
        require_equals = true,
    )]
    pub dry_run: bool,

    /// Page size for every command that takes `-n/--max-results`, when `-n` is not given; other
    /// commands and raw requests ignore it
    ///
    /// It is clamped to the range that command's `-n` takes, and `-n` wins
    /// when both are given. A raw request carries its page size in its own
    /// query string.
    #[arg(long = "limit", global = true, help_heading = GLOBAL_OPTIONS, env = "XURL_LIMIT")]
    pub limit: Option<i32>,

    /// The `meta.next_token` of the previous page, for every command whose endpoint pages; other
    /// commands and raw requests ignore it
    ///
    /// A command whose endpoint pages answers with `meta.next_token` while
    /// more results remain; run the same command again with `--cursor <token>`
    /// (or `XURL_CURSOR=<token>`) for the next page. The token is sent as the
    /// endpoint's page token, `pagination_token` or `next_token`. A raw
    /// request carries its page token in its own URL.
    ///
    /// Read from `XURL_CURSOR` only when neither `--cursor` nor `--after` is
    /// typed.
    #[arg(
        long = "cursor",
        global = true, help_heading = GLOBAL_OPTIONS,
        value_name = "TOKEN",
        overrides_with_all = ["cursor", "after"],
        help = "The `meta.next_token` of the previous page, for every command whose endpoint pages; other commands and raw requests ignore it [env: XURL_CURSOR]",
        long_help = "The `meta.next_token` of the previous page, for every command whose endpoint pages; other commands and raw requests ignore it\n\nA command whose endpoint pages answers with `meta.next_token` while more results remain; run the same command again with `--cursor <token>` (or `XURL_CURSOR=<token>`) for the next page. The token is sent as the endpoint's page token, `pagination_token` or `next_token`. A raw request carries its page token in its own URL.\n\nRead from XURL_CURSOR only when neither --cursor nor --after is typed.\n\n[env: XURL_CURSOR]",
    )]
    pub cursor: Option<String>,

    /// Documented alias for `--cursor`.
    ///
    /// X's API does not offer offset-style pagination (`--page 2` is not
    /// addressable). Passing `--page` returns a canonical
    /// `unsupported-pagination` envelope on stderr suggesting `--cursor`
    /// instead. Exposed so agents trained on offset-pagination conventions
    /// get a structured error rather than a silent no-op.
    #[arg(
        long = "page",
        global = true, help_heading = GLOBAL_OPTIONS,
        env = "XURL_PAGE",
        value_name = "N",
        conflicts_with = "cursor"
    )]
    pub page: Option<String>,

    /// Documented alias for `--cursor` (`--after <token>`).
    ///
    /// Threads through to the same `pagination_token` query parameter as
    /// `--cursor`. Exposed so agents that picked up "after-style" pagination
    /// from other CLIs (`gh`, `kubectl`) get a working flag.
    ///
    /// Read from `XURL_AFTER` only when neither `--cursor` nor `--after` is
    /// typed.
    #[arg(
        long = "after",
        global = true, help_heading = GLOBAL_OPTIONS,
        value_name = "TOKEN",
        overrides_with_all = ["cursor", "after"],
        conflicts_with = "page",
        help = "Documented alias for `--cursor` [env: XURL_AFTER]",
        long_help = "Documented alias for `--cursor` (`--after <token>`).\n\nThreads through to the same `pagination_token` query parameter as `--cursor`. Exposed so agents that picked up \"after-style\" pagination from other CLIs (`gh`, `kubectl`) get a working flag.\n\nRead from XURL_AFTER only when neither --cursor nor --after is typed.\n\n[env: XURL_AFTER]",
    )]
    pub after: Option<String>,

    /// Subcommand to run
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// URL for raw mode (positional, only when no subcommand)
    #[arg(value_hint = clap::ValueHint::Url)]
    pub url: Option<String>,
}

/// All subcommands.
#[derive(Subcommand, Debug)]
#[non_exhaustive]
pub enum Commands {
    // ── Posting ──────────────────────────────────────────────────────
    /// Post to X
    #[command(after_help = POST_HELP)]
    Post {
        /// The text to post
        text: String,
        /// Media ID(s) to attach (repeatable)
        #[arg(long = "media-id")]
        media_ids: Vec<String>,
        /// Share a clip of another post's video: its id or URL. Needs --clip-start and --clip-end; cannot be combined with --media-id
        #[arg(
            long,
            value_name = "POST",
            requires_all = ["clip_start", "clip_end"],
            conflicts_with = "media_ids"
        )]
        clip: Option<String>,
        /// Second of the video at which the clip starts
        #[arg(
            long = "clip-start",
            value_name = "SECONDS",
            requires = "clip",
            allow_negative_numbers = true
        )]
        clip_start: Option<u32>,
        /// Second of the video at which the clip ends. X takes a clip of 5 to 60 seconds, at most 30% of the video
        #[arg(
            long = "clip-end",
            value_name = "SECONDS",
            requires = "clip",
            allow_negative_numbers = true
        )]
        clip_end: Option<u32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Reply to a post
    #[command(after_help = REPLY_HELP)]
    Reply {
        /// Post ID or URL to reply to
        post_id: String,
        /// The reply text
        text: String,
        /// Media ID(s) to attach (repeatable)
        #[arg(long = "media-id")]
        media_ids: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Quote a post
    #[command(after_help = QUOTE_HELP)]
    Quote {
        /// Post ID or URL to quote
        post_id: String,
        /// The quote text
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Delete a post
    #[command(after_help = DELETE_HELP)]
    Delete {
        /// Post ID or URL to delete
        post_id: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Post drafts ──────────────────────────────────────────────────
    /// Your post drafts: list them, save one, and remove one
    #[command(after_help = families::drafts::page())]
    Drafts {
        /// `drafts` verb to dispatch.
        #[command(subcommand)]
        action: DraftsCommands,
    },

    // ── Reading ──────────────────────────────────────────────────────
    /// Read a post
    #[command(after_help = READ_HELP)]
    Read {
        /// Post ID or URL to read
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read the conversation a post belongs to, as a reply tree
    #[command(after_help = THREAD_HELP)]
    Thread {
        /// Post ID or URL
        post: String,
        /// Search pages to fetch, 100 posts each, each post billed [1..25]
        #[arg(
            long,
            value_name = "N",
            default_value_t = xdk::api::DEFAULT_THREAD_PAGES,
            value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_THREAD_PAGES))
        )]
        max_pages: u32,
        /// Add each author's id, username, and name; X bills each distinct author once
        #[arg(long)]
        authors: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Report impressions and engagement for your posts over a time window
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/overview
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = ANALYTICS_HELP)]
    Analytics {
        /// Post IDs or URLs, 1 to 100
        #[arg(value_name = "POST_ID", required = true, num_args = 1..)]
        post_ids: Vec<String>,
        /// Start of the window (RFC 3339 with a zone, such as
        /// 2026-10-01T00:00:00Z)
        #[arg(long, value_name = "TIME")]
        start: String,
        /// End of the window (RFC 3339 with a zone); after the start
        #[arg(long, value_name = "TIME")]
        end: String,
        /// Bucket size (X's default is total, one bucket for the window)
        #[arg(long, value_parser = ["hourly", "daily", "weekly", "total"])]
        granularity: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Count the recent posts that match a query, per time bucket
    #[command(after_help = SEARCH_COUNTS_HELP)]
    SearchCounts {
        /// Search query, as `xr search` takes it
        query: String,
        /// Bucket size (X's default is hour)
        #[arg(long, value_parser = ["minute", "hour", "day"])]
        granularity: Option<String>,
        /// Oldest moment counted (RFC 3339 with a zone, such as
        /// 2026-10-25T00:00:00Z); within the last seven days
        #[arg(long, value_name = "TIME")]
        start: Option<String>,
        /// Moment the count stops, exclusive (RFC 3339 with a zone)
        #[arg(long, value_name = "TIME")]
        end: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Find accounts by keyword
    #[command(after_help = SEARCH_USERS_HELP)]
    SearchUsers {
        #[arg(help = format!("Search query. {}", output::user_search_rule()))]
        query: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Look up 1 to 100 accounts by handle or by id in one request
    #[command(after_help = USERS_HELP)]
    Users {
        #[arg(
            value_name = "ACCOUNT",
            required = true,
            num_args = 1..,
            help = format!(
                "The accounts to look up, 1 to 100: all usernames or all user ids. {}",
                output::account_rule()
            )
        )]
        accounts: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the posts a user wrote
    #[command(after_help = USER_POSTS_HELP)]
    UserPosts {
        #[arg(value_name = "ACCOUNT", help = format!("The account whose posts to read. {}", output::account_rule()))]
        target_username: String,
        /// Number of results (5-100; a lower value is raised to 5, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Read 1 to 100 posts by id or URL in one request
    #[command(after_help = POSTS_HELP)]
    Posts {
        /// Post IDs or URLs, 1 to 100
        #[arg(value_name = "POST_ID", required = true, num_args = 1..)]
        post_ids: Vec<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Search recent posts
    #[command(after_help = SEARCH_HELP)]
    Search {
        /// Search query
        query: String,
        /// Number of results (10-100; a lower value is raised to 10, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    /// List the users who liked a post
    #[command(after_help = LIKERS_HELP)]
    Likers {
        /// Post ID or URL
        post_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the users who reposted a post
    #[command(after_help = REPOSTERS_HELP)]
    Reposters {
        /// Post ID or URL
        post_id: String,
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List the posts that quote a post
    #[command(after_help = QUOTES_HELP)]
    Quotes {
        /// Post ID or URL
        post_id: String,
        /// Number of results (10-100; a lower value is raised to 10, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── User Info ────────────────────────────────────────────────────
    /// Show the authenticated user's profile
    #[command(after_help = WHOAMI_HELP)]
    Whoami {
        /// Answer from the account the store holds for the login (id,
        /// username, display name) with no request; ask X when it holds
        /// none yet. `source` says which answered.
        ///
        /// The stored names are what X answered when a login for this account
        /// last asked, in any app, so a rename shows once one of them asks
        /// again, as a live `xr whoami` does. The login's token is not
        /// checked either: an expired login still answers, so
        /// `--cached` is no test of a credential. `xr --dry-run whoami` says
        /// whether the token has expired.
        #[arg(long)]
        cached: bool,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Look up a user by username
    #[command(after_help = USER_HELP)]
    User {
        /// Username to look up
        #[arg(value_name = "USERNAME")]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Timeline & Mentions ──────────────────────────────────────────
    /// Show your home timeline
    #[command(after_help = TIMELINE_HELP)]
    Timeline {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show your recent mentions
    #[command(after_help = MENTIONS_HELP)]
    Mentions {
        /// Number of results (5-100; a lower value is raised to 5, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Engagement ───────────────────────────────────────────────────
    /// Like a post
    #[command(after_help = LIKE_HELP)]
    Like {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unlike a post
    #[command(after_help = UNLIKE_HELP)]
    Unlike {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Hide a reply to your post
    #[command(after_help = HIDE_HELP)]
    Hide {
        /// Reply post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Show a hidden reply to your post again
    #[command(after_help = UNHIDE_HELP)]
    Unhide {
        /// Reply post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Repost a post
    #[command(after_help = REPOST_HELP)]
    Repost {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Undo a repost
    #[command(after_help = UNREPOST_HELP)]
    Unrepost {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Bookmark a post
    #[command(after_help = BOOKMARK_HELP)]
    Bookmark {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Remove a bookmark
    #[command(after_help = UNBOOKMARK_HELP)]
    Unbookmark {
        /// Post ID or URL
        post_id: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List your bookmarks
    #[command(after_help = BOOKMARKS_HELP)]
    Bookmarks {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Your bookmark folders, and the posts in each
    #[command(after_help = families::bookmark_folders::page())]
    BookmarkFolders {
        /// `bookmark-folders` verb to dispatch.
        #[command(subcommand)]
        action: BookmarkFoldersCommands,
    },
    /// List your liked posts
    #[command(after_help = LIKES_HELP)]
    Likes {
        /// Number of results (5-100; a lower value is raised to 5, X's
        /// minimum). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Social Graph ─────────────────────────────────────────────────
    /// Follow a user
    #[command(after_help = FOLLOW_HELP)]
    Follow {
        #[arg(value_name = "ACCOUNT", help = format!("The account to follow. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unfollow a user
    #[command(after_help = UNFOLLOW_HELP)]
    Unfollow {
        #[arg(value_name = "ACCOUNT", help = format!("The account to unfollow. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List users you follow
    #[command(after_help = FOLLOWING_HELP)]
    Following {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        #[arg(long = "of", value_name = "ACCOUNT", help = format!("The account to list following for (default: you). {}", output::account_rule()))]
        of: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List your followers
    #[command(after_help = FOLLOWERS_HELP)]
    Followers {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        #[arg(long = "of", value_name = "ACCOUNT", help = format!("The account to list followers for (default: you). {}", output::account_rule()))]
        of: Option<String>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Mute a user
    #[command(after_help = MUTE_HELP)]
    Mute {
        #[arg(value_name = "ACCOUNT", help = format!("The account to mute. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unmute a user
    #[command(after_help = UNMUTE_HELP)]
    Unmute {
        #[arg(value_name = "ACCOUNT", help = format!("The account to unmute. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List users you have muted
    #[command(after_help = MUTED_HELP)]
    Muted {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Block a user
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/users/blocks/introduction
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = BLOCK_HELP)]
    Block {
        #[arg(value_name = "ACCOUNT", help = format!("The account to block. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Unblock a user
    ///
    /// X's docs list this endpoint as Enterprise only: https://docs.x.com/x-api/users/blocks/introduction
    #[expect(
        rustdoc::bare_urls,
        reason = "clap prints this doc comment as help text, where an autolink's angle brackets would show"
    )]
    #[command(after_help = UNBLOCK_HELP)]
    Unblock {
        #[arg(value_name = "ACCOUNT", help = format!("The account to unblock. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List users you have blocked
    #[command(after_help = BLOCKED_HELP)]
    Blocked {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Usage ─────────────────────────────────────────────────────────
    /// Show API usage (post caps, daily breakdown)
    #[command(after_help = USAGE_HELP)]
    Usage {
        /// Usage family subcommand; bare `xr usage` reads `/2/usage/tweets`.
        #[command(subcommand)]
        target: Option<UsageCommands>,

        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Direct Messages ──────────────────────────────────────────────
    /// Send a direct message
    #[command(after_help = DM_HELP)]
    Dm {
        #[arg(value_name = "ACCOUNT", help = format!("The account to message. {}", output::account_rule()))]
        target_username: String,
        /// Message text
        text: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Start a group conversation, send into one, or read one
    #[command(after_help = families::conversations::page())]
    Conversations {
        /// `conversations` verb to dispatch.
        #[command(subcommand)]
        action: ConversationsCommands,
    },
    /// Read or delete one direct message, by event id
    #[command(after_help = families::conversations::dm_events::page())]
    DmEvents {
        /// `dm-events` verb to dispatch.
        #[command(subcommand)]
        action: DmEventsCommands,
    },
    /// Stop a user sending you direct messages
    #[command(after_help = DM_BLOCK_HELP)]
    DmBlock {
        #[arg(value_name = "ACCOUNT", help = format!("The account to block from sending you direct messages. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// Let a user send you direct messages again
    #[command(after_help = DM_UNBLOCK_HELP)]
    DmUnblock {
        #[arg(value_name = "ACCOUNT", help = format!("The account to unblock. {}", output::account_rule()))]
        target_username: String,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },
    /// List recent direct messages
    #[command(after_help = DMS_HELP)]
    Dms {
        /// Number of results (1-100). Overrides global `--limit` when set.
        #[arg(short = 'n', long = "max-results")]
        max_results: Option<i32>,
        /// Shortcut flags shared with every other shortcut command.
        #[command(flatten)]
        common: CommonFlags,
    },

    // ── Lists ────────────────────────────────────────────────────────
    /// Your lists, a list's posts and members, and following and pinning
    #[command(after_help = families::lists::page())]
    Lists {
        /// `lists` verb to dispatch.
        #[command(subcommand)]
        action: ListsCommands,
    },

    // ── Communities ──────────────────────────────────────────────────
    /// Search communities, and read one
    #[command(after_help = families::communities::page())]
    Communities {
        /// `communities` verb to dispatch.
        #[command(subcommand)]
        action: CommunitiesCommands,
    },

    // ── News ─────────────────────────────────────────────────────────
    /// Search news stories, and read one
    #[command(after_help = families::news::page())]
    News {
        /// `news` verb to dispatch.
        #[command(subcommand)]
        action: NewsCommands,
    },

    // ── Spaces ───────────────────────────────────────────────────────
    /// Find Spaces by keyword, id, or creator, and read their posts
    #[command(after_help = families::spaces::page())]
    Spaces {
        /// `spaces` verb to dispatch.
        #[command(subcommand)]
        action: SpacesCommands,
    },

    // ── Filtered stream ──────────────────────────────────────────────
    /// The filtered stream's rules
    #[command(after_help = families::stream::stream_rules::page())]
    Stream {
        /// `stream` noun to dispatch.
        #[command(subcommand)]
        action: StreamCommands,
    },

    // ── Articles ─────────────────────────────────────────────────────
    /// Write and publish long-form X Articles
    #[command(after_help = families::articles::page())]
    Articles {
        /// `articles` verb to dispatch.
        #[command(subcommand)]
        action: ArticlesCommands,
    },

    // ── Community Notes ──────────────────────────────────────────────
    /// Write Community Notes through X's AI Note Writer API
    #[command(after_help = families::notes::page())]
    Notes {
        /// `notes` verb to dispatch.
        #[command(subcommand)]
        action: NotesCommands,
    },

    // ── Trends ───────────────────────────────────────────────────────
    /// Trends for a place, and your personalized trends
    #[command(after_help = families::trends::page())]
    Trends {
        /// `trends` verb to dispatch.
        #[command(subcommand)]
        action: TrendsCommands,
    },

    // ── Broadcasts ───────────────────────────────────────────────────
    /// Your broadcasts, scheduled broadcasts, chat, co-hosts, moderators, and stream sources
    #[command(after_help = families::broadcasts::root_page())]
    Broadcasts {
        /// `broadcasts` family subcommand.
        #[command(subcommand)]
        target: BroadcastsCommands,
    },

    // ── Calls ────────────────────────────────────────────────────────
    /// X calls, and the calls on your calendar (preview)
    ///
    /// A preview: X marks the Calls API as in development and not yet
    /// generally available, so its requests and the scopes it takes may
    /// change before it is.
    #[command(after_help = families::calls::root_page())]
    Calls {
        /// `calls` family subcommand.
        #[command(subcommand)]
        target: CallsCommands,
    },

    // ── Webhooks ─────────────────────────────────────────────────────
    /// Webhook registration, subscriptions, stream links, a local listener, and replay
    #[command(after_help = families::webhooks::root_page())]
    Webhooks {
        /// `webhooks` verb to dispatch.
        #[command(subcommand)]
        action: WebhooksCommands,
    },

    // ── Auth ─────────────────────────────────────────────────────────
    /// Authentication management
    #[command(after_help = AUTH_HELP)]
    Auth {
        /// `auth` subcommand to dispatch (`oauth2`, `oauth1`, `app`, …).
        #[command(subcommand)]
        command: AuthCommands,
    },

    // ── Media ────────────────────────────────────────────────────────
    /// Media upload, lookup by key, video metrics, alt text, and subtitles
    #[command(after_help = MEDIA_HELP)]
    Media {
        /// `media` subcommand to dispatch.
        #[command(subcommand)]
        command: MediaCommands,
    },

    // ── Skill bundle ─────────────────────────────────────────────────
    /// Install or manage the xurl-rs skill bundle
    ///
    /// Namespace for bundle operations. `xr skill install <host>` writes the
    /// skill that `xr` carries into a host's canonical skills directory, where
    /// agents find its `SKILL.md`.
    #[command(after_help = "Examples:
  xr skill install claude                      # install bundle to Claude Code
  xr skill install claude --dry-run            # say where it would be written, without writing
  xr skill install --all                       # install across every known host
  xr skill install codex --output json         # JSON envelope for agent consumption
  xr skill install --all --dry-run --output json  # multi-host dry-run envelope")]
    Skill {
        /// `skill` subcommand to dispatch (`install` or `update`).
        #[command(subcommand)]
        cmd: SkillCmd,
    },

    // ── Meta ─────────────────────────────────────────────────────────
    /// Show JSON Schema for a command's response type
    #[command(
        after_help = SCHEMA_HELP,
        group(ArgGroup::new("scope").args(["command", "common", "envelope", "list", "all"])),
        group(ArgGroup::new("path_root").args(["command", "common"]))
    )]
    Schema {
        /// The command's words, as `xr help` takes them (e.g. `post`, `webhooks subscriptions count`)
        #[arg(value_name = "COMMAND")]
        command: Vec<String>,
        /// Print the command's complete standalone schema, as committed under `schema/responses/`
        #[arg(long, requires = "command", conflicts_with = "path")]
        full: bool,
        /// Print the API response wrapper every typed command shares, with its shared definitions
        #[arg(long)]
        common: bool,
        /// Print the node at a dot path into the command's `data`, or into the wrapper with `--common`
        #[arg(long, value_name = "DOT_PATH", requires = "path_root")]
        path: Option<String>,
        /// List all commands and their response types
        #[arg(long)]
        list: bool,
        /// Output all schemas as a single JSON document
        #[arg(long)]
        all: bool,
        /// Output the canonical agent-native output envelope schema
        #[arg(long)]
        envelope: bool,
    },

    /// Generate shell completion script
    #[command(after_help = COMPLETIONS_HELP)]
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Show xurl version information
    #[command(after_help = VERSION_HELP)]
    Version,

    /// Print a curated gallery of invocation examples grouped by use case
    #[command(after_help = EXAMPLES_HELP)]
    Examples,

    /// Validate a JSON document against a bundled response schema.
    ///
    /// Reads JSON from stdin (when no file argument is given or `-` is
    /// passed) or from the supplied file, deserializes it into the
    /// requested typed response, and emits an `ok` / `validation-failed`
    /// envelope. Use `--schema` to pin a specific shape (e.g. `post`,
    /// `user`); without it the command auto-detects from the top-level
    /// shape.
    #[command(after_help = VALIDATE_HELP)]
    Validate {
        /// File path to read JSON from. Pass `-` or omit to read from stdin.
        #[arg(value_name = "FILE")]
        file: Option<String>,

        /// Schema name to validate against; the list comes from the alias
        /// table in `commands::validate`.
        #[arg(long = "schema", value_name = "NAME", help = commands::validate::schema_arg_help())]
        schema: Option<String>,
    },
}

/// Common flags shared by shortcut commands.
///
/// `--verbose` is intentionally absent here; it lives on the root [`Cli`]
/// as a global flag with `XURL_VERBOSE` env backing, so subcommands inherit
/// it without local duplication.
#[derive(clap::Args, Debug, Clone)]
pub struct CommonFlags {
    #[arg(long = "auth", help = accepted_auth::every_scheme_help())]
    pub auth_type: Option<String>,

    /// `OAuth2` login to act as, by the name it is stored under: its username, or the name given to
    /// `xr auth oauth2`
    #[arg(short = 'u', long = "username")]
    pub username: Option<String>,

    /// Add X-B3-Flags trace header
    #[arg(short = 't', long = "trace")]
    pub trace: bool,
}
