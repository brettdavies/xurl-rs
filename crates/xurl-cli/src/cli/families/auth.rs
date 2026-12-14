//! The `xr auth` family: its clap declarations and help.

use clap::Subcommand;
use clap::builder::FalseyValueParser;

/// `xr auth` parent help — points to subcommands.
pub(in crate::cli) const AUTH_HELP: &str = "\
Examples:
  Browser-based OAuth2 (default):
    xr auth oauth2
  Headless OAuth2 (servers, containers):
    xr auth oauth2 --no-browser --step 1
  Bearer token for read-only / search, piped so it never reaches argv:
    op read 'op://<vault>/<item>/bearer_token' | xr auth app --bearer-token-file -
  Show current auth state, machine-readable:
    xr auth status --output json
";

/// `xr auth oauth2` — browser + headless flows.
const AUTH_OAUTH2_HELP: &str = "\
Examples:
  Interactive browser flow (default):
    xr auth oauth2
  Headless step 1 (generate auth URL on a server / container):
    xr auth oauth2 --no-browser --step 1
  Headless step 2 (paste the redirect URL after authorizing):
    xr auth oauth2 --no-browser --step 2 --auth-url 'https://localhost/callback?code=...&state=...'
  Headless step 2 reading the URL from stdin (recommended on shared boxes):
    echo 'https://localhost/callback?code=...&state=...' | xr auth oauth2 --no-browser --step 2 --auth-url - --output json
  Label the saved token with a specific username (skips /2/users/me):
    xr auth oauth2 alice --output json
  Sign in with only the scopes a task needs (offline.access is always added):
    xr auth oauth2 --scopes tweet.read,users.read
  Same, headless:
    xr auth oauth2 --no-browser --step 1 --scopes tweet.read,users.read --output json
  Sign in and record that the account owns the developer app:
    xr auth oauth2 --owner me
";

/// `xr auth oauth1` — non-interactive OAuth1 setup.
const AUTH_OAUTH1_HELP: &str = "\
Examples:
  Configure OAuth1 with one secret piped from a vault and the others read
  from files, so none reaches argv (stdin carries one value):
    op read 'op://<vault>/<item>/token_secret' | xr auth oauth1 --consumer-key CK \\
      --consumer-secret-file consumer-secret.txt \\
      --access-token-file access-token.txt --token-secret-file -
  Every secret from a file, with JSON envelope for scripted setup:
    xr auth oauth1 --consumer-key CK \\
      --consumer-secret-file consumer-secret.txt \\
      --access-token-file access-token.txt \\
      --token-secret-file token-secret.txt --output json
  Record that the pair's account owns the developer app:
    xr auth oauth1 --consumer-key CK --consumer-secret-file consumer-secret.txt \\
      --access-token-file access-token.txt --token-secret-file token-secret.txt \\
      --owner me
";

/// `xr auth app` — bearer-token configuration.
const AUTH_APP_HELP: &str = "\
Examples:
  Store the bearer token, piped from a vault so it never reaches argv:
    op read 'op://<vault>/<item>/bearer_token' | xr auth app --bearer-token-file -
  Same from an env var, JSON envelope:
    printenv XURL_BEARER_TOKEN | xr auth app --bearer-token-file - --output json
  Read it from a file:
    xr auth app --bearer-token-file bearer-token.txt
  Test the configured bearer:
    xr auth status --output json
";

/// `xr auth status` — paired text + JSON.
const AUTH_STATUS_HELP: &str = "\
Examples:
  Show current auth state (text):
    xr auth status
  Same, machine-readable:
    xr auth status --output json
  Quiet + JSON for agent consumption:
    xr auth status --quiet --output json
";

/// `xr auth clear` — destructive op; advertise non-interactive shape.
const AUTH_CLEAR_HELP: &str = "\
Examples:
  Clear all tokens (text):
    xr auth clear --all
  Clear only the bearer token (JSON envelope):
    xr auth clear --bearer --output json
  Clear a single OAuth2 user:
    xr auth clear --oauth2-username alice --output json
  Non-interactive (CI, agent); --force confirms it:
    xr auth clear --all --force --no-interactive --output json
";

/// `xr auth apps` parent help — points to subcommands.
const AUTH_APPS_HELP: &str = "\
Examples:
  Register a new app, with the secret piped from a vault so it never reaches argv:
    op read 'op://<vault>/<item>/client_secret' | xr auth apps add my-app --client-id ID --client-secret-file -
  List registered apps (JSON):
    xr auth apps list --output json
  Rotate the secret of an existing app from a file:
    xr auth apps update my-app --client-secret-file client-secret.txt
  Inspect or set the stored OAuth2 redirect URI:
    xr auth apps redirect-uri get my-app --output json
";

/// `xr auth default` — paired text + JSON.
const AUTH_DEFAULT_HELP: &str = "\
Examples:
  Interactive picker (TTY):
    xr auth default
  Set default by name:
    xr auth default my-app
  Set default app + username together:
    xr auth default my-app alice
  Non-interactive fail-fast if no name is supplied:
    xr auth default --no-interactive --output json
";

/// `xr auth apps add` examples.
const APPS_ADD_HELP: &str = "\
Examples:
  Register a new app, with the secret piped from a vault so it never reaches argv:
    op read 'op://<vault>/<item>/client_secret' | xr auth apps add my-app --client-id ID --client-secret-file -
  Read the secret from a file:
    xr auth apps add my-app --client-id ID --client-secret-file client-secret.txt
  Register with a custom redirect URI:
    xr auth apps add my-app --client-id ID --client-secret-file client-secret.txt \\
      --redirect-uri https://localhost:8443/callback
  Register, JSON envelope for scripted setup:
    op read 'op://<vault>/<item>/client_secret' | xr auth apps add my-app --client-id ID --client-secret-file - --output json
";

/// `xr auth apps update` examples.
const APPS_UPDATE_HELP: &str = "\
Examples:
  Rotate the client secret, piped from a vault so it never reaches argv:
    op read 'op://<vault>/<item>/client_secret' | xr auth apps update my-app --client-secret-file -
  Update the redirect URI:
    xr auth apps update my-app --redirect-uri https://localhost:8443/callback
  Clear the stored redirect URI (pass empty string):
    xr auth apps update my-app --redirect-uri \"\"
  Rotate from a file, JSON envelope:
    xr auth apps update my-app --client-secret-file client-secret.txt --output json
  Record that the signed-in account owns the developer app:
    xr auth apps update my-app --owner me
  Forget the recorded owner (pass empty string):
    xr auth apps update my-app --owner \"\"
";

/// `xr auth apps remove` — destructive op; advertise non-interactive shape.
const APPS_REMOVE_HELP: &str = "\
Examples:
  Remove a registered app (text):
    xr auth apps remove my-app
  Remove (JSON envelope):
    xr auth apps remove my-app --output json
  Non-interactive removal in CI; --force confirms it:
    xr auth apps remove my-app --force --no-interactive --output json
";

/// `xr auth apps list` — paired text + JSON.
const APPS_LIST_HELP: &str = "\
Examples:
  List registered apps (text):
    xr auth apps list
  List (JSON envelope):
    xr auth apps list --output json
  Quiet + JSON for clean agent consumption:
    xr auth apps list --quiet --output json
";

/// `xr auth apps redirect-uri` parent help.
const APPS_REDIRECT_URI_HELP: &str = "\
Examples:
  Show the effective redirect URI and its source:
    xr auth apps redirect-uri get my-app --output json
  Set the stored redirect URI:
    xr auth apps redirect-uri set my-app https://localhost:8443/callback
  Clear the stored redirect URI (empty value):
    xr auth apps redirect-uri set my-app \"\"
";

/// `xr auth apps redirect-uri get` examples.
const REDIRECT_URI_GET_HELP: &str = "\
Examples:
  Show the effective URI for the default app (text):
    xr auth apps redirect-uri get
  Show for a specific app (JSON envelope):
    xr auth apps redirect-uri get my-app --output json
  Compare env-var override vs stored value:
    REDIRECT_URI=https://example/callback xr auth apps redirect-uri get my-app --output json
";

/// `xr auth apps redirect-uri set` examples.
const REDIRECT_URI_SET_HELP: &str = "\
Examples:
  Set a custom redirect URI:
    xr auth apps redirect-uri set my-app https://localhost:8443/callback
  Same, JSON envelope:
    xr auth apps redirect-uri set my-app https://localhost:8443/callback --output json
  Clear the stored URI (empty string):
    xr auth apps redirect-uri set my-app \"\"
";

/// What `--owner` records, as each command that takes it explains it.
/// `$values` says what ACCOUNT can be. No price is named: the rate card is the
/// one source of amounts, and help is static.
macro_rules! owner_help {
    ($values:literal) => {
        concat!(
            "Record which account owns the app's developer app\n\n",
            "X prices a read at its Owned Reads price, a fraction of the normal read \
             price, only when both hold: the read is of the signed-in account's own data \
             (posts, mentions, likes, bookmarks, followers, following, lists, blocks, \
             mutes), and that account owns the developer app. No X API reports the \
             owner, so xr prices those reads at the normal rate until told. ",
            $values,
            "\n\nSee https://github.com/brettdavies/xurl-rs/blob/main/crates/xurl-cli/\
             README.md#owned-reads-and-the-app-owner"
        )
    };
}

/// A required secret's two sources, exactly one of which is given: the plain
/// flag, or its file twin that keeps the value out of argv.
fn secret_source(plain: &'static str, file: &'static str) -> clap::ArgGroup {
    clap::ArgGroup::new(format!("{plain}_source"))
        .args([plain, file])
        .required(true)
        .multiple(false)
}

/// Auth subcommands.
#[derive(Subcommand, Debug)]
pub enum AuthCommands {
    /// Configure `OAuth2` authentication
    #[command(after_help = AUTH_OAUTH2_HELP)]
    Oauth2 {
        /// Enable manual two-step flow for headless machines (SSH, containers)
        ///
        /// A typed `--step` implies it. Auto-engages when stdout is not a TTY
        /// (piped runs, CI) so headless callers receive the auth URL instead
        /// of a silent `open::that` spawn that nothing will see. The
        /// `XURL_NO_BROWSER` env var sets this by default on machines that
        /// should never attempt to open a browser. Honours `1` / `true` /
        /// `yes` / `on` as truthy and `0` / `false` / `no` / `off` / empty as
        /// falsey (the same `FalseyValueParser` shape used by every other
        /// env-backed boolean flag).
        #[arg(
            long,
            env = "XURL_NO_BROWSER",
            value_parser = FalseyValueParser::new(),
            num_args = 0..=1,
            default_value_t = false,
            default_missing_value = "true",
            require_equals = true,
        )]
        no_browser: bool,
        /// Step of the no-browser flow: 1 (generate auth URL) or 2 (complete exchange)
        ///
        /// A typed step runs the no-browser flow by itself, so `--no-browser`
        /// is not needed beside it; `--no-browser=false` beside a step is
        /// refused.
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=2))]
        step: Option<u8>,
        /// Redirect URL from browser (step 2). Use '-' to read from stdin (recommended on shared machines)
        #[arg(long = "auth-url", requires = "step")]
        auth_url: Option<String>,
        /// Request only these comma-separated scopes, plus offline.access (default: every scope)
        ///
        /// A sign-in asks for every scope `xr` can use unless this names a
        /// subset. `offline.access` is always added, because without a refresh
        /// token the login ends within hours. A name X does not define is
        /// rejected with the list of valid ones. `media.write` is deprecated
        /// and requests `media`, which covers access to media as well as
        /// upload. Step 2 of the headless flow takes the scopes step 1 saved,
        /// so the flag belongs on step 1.
        #[arg(long, value_name = "SCOPES", value_delimiter = ',')]
        scopes: Option<Vec<String>>,
        /// Username to label the saved token (bypasses `/2/users/me` lookup when supplied)
        #[arg(value_name = "USERNAME")]
        username: Option<String>,
        /// What `--owner` names, as given.
        #[arg(
            long,
            value_name = "ACCOUNT",
            help = "Record which account owns the app's developer app",
            long_help = owner_help!(
                "ACCOUNT is `me`, the account that signs in, a numeric user id, or a handle. \
                 An empty string forgets the owner."
            )
        )]
        owner: Option<String>,
    },
    /// Configure `OAuth1` authentication
    #[command(
        after_help = AUTH_OAUTH1_HELP,
        group(secret_source("consumer_secret", "consumer_secret_file")),
        group(secret_source("access_token", "access_token_file")),
        group(secret_source("token_secret", "token_secret_file")),
    )]
    Oauth1 {
        /// Consumer key
        #[arg(long = "consumer-key")]
        consumer_key: String,
        /// Consumer secret
        #[arg(long = "consumer-secret")]
        consumer_secret: Option<String>,
        /// File holding the consumer secret; '-' reads it from stdin
        #[arg(long = "consumer-secret-file", value_name = "PATH")]
        consumer_secret_file: Option<String>,
        /// Access token
        #[arg(long = "access-token")]
        access_token: Option<String>,
        /// File holding the access token; '-' reads it from stdin
        #[arg(long = "access-token-file", value_name = "PATH")]
        access_token_file: Option<String>,
        /// Token secret
        #[arg(long = "token-secret")]
        token_secret: Option<String>,
        /// File holding the token secret; '-' reads it from stdin
        #[arg(long = "token-secret-file", value_name = "PATH")]
        token_secret_file: Option<String>,
        /// What `--owner` names, as given.
        #[arg(
            long,
            value_name = "ACCOUNT",
            help = "Record which account owns the app's developer app",
            long_help = owner_help!(
                "ACCOUNT is `me`, the pair's account, a numeric user id, or a handle. An empty \
                 string forgets the owner."
            )
        )]
        owner: Option<String>,
    },
    /// Configure app-auth (bearer token)
    #[command(
        after_help = AUTH_APP_HELP,
        group(secret_source("bearer_token", "bearer_token_file")),
    )]
    App {
        /// Bearer token
        #[arg(long = "bearer-token")]
        bearer_token: Option<String>,
        /// File holding the bearer token; '-' reads it from stdin
        #[arg(long = "bearer-token-file", value_name = "PATH")]
        bearer_token_file: Option<String>,
    },
    /// Show authentication status
    #[command(after_help = AUTH_STATUS_HELP)]
    Status,
    /// Clear authentication tokens
    #[command(after_help = AUTH_CLEAR_HELP)]
    Clear {
        /// Clear all authentication
        #[arg(long)]
        all: bool,
        /// Clear `OAuth1` tokens
        #[arg(long)]
        oauth1: bool,
        /// Clear `OAuth2` token for username
        #[arg(long = "oauth2-username")]
        oauth2_username: Option<String>,
        /// Clear bearer token
        #[arg(long)]
        bearer: bool,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
    },
    /// Manage registered X API apps
    #[command(after_help = AUTH_APPS_HELP)]
    Apps {
        /// `apps` subcommand to dispatch (`add`, `list`, `update`, …).
        #[command(subcommand)]
        command: AppCommands,
    },
    /// Set default app and/or user
    #[command(after_help = AUTH_DEFAULT_HELP)]
    Default {
        /// App name (optional)
        app_name: Option<String>,
        /// Username (optional)
        username: Option<String>,
    },
}

/// App management subcommands.
#[derive(Subcommand, Debug)]
pub enum AppCommands {
    /// Register a new X API app
    #[command(
        after_help = APPS_ADD_HELP,
        group(secret_source("client_secret", "client_secret_file")),
    )]
    Add {
        /// App name
        name: String,
        /// `OAuth2` client ID
        #[arg(long = "client-id")]
        client_id: String,
        /// `OAuth2` client secret
        #[arg(long = "client-secret")]
        client_secret: Option<String>,
        /// File holding the `OAuth2` client secret; '-' reads it from stdin
        #[arg(long = "client-secret-file", value_name = "PATH")]
        client_secret_file: Option<String>,
        /// `OAuth2` redirect URI (https or http on loopback)
        #[arg(long = "redirect-uri")]
        redirect_uri: Option<String>,
    },
    /// Update credentials for an existing app
    #[command(after_help = APPS_UPDATE_HELP)]
    Update {
        /// App name
        name: String,
        /// `OAuth2` client ID
        #[arg(long = "client-id")]
        client_id: Option<String>,
        /// `OAuth2` client secret
        #[arg(long = "client-secret")]
        client_secret: Option<String>,
        /// File holding the `OAuth2` client secret; '-' reads it from stdin
        #[arg(
            long = "client-secret-file",
            value_name = "PATH",
            conflicts_with = "client_secret"
        )]
        client_secret_file: Option<String>,
        /// `OAuth2` redirect URI (https or http on loopback); empty string clears
        #[arg(long = "redirect-uri")]
        redirect_uri: Option<String>,
        /// What `--owner` names, as given.
        #[arg(
            long,
            value_name = "ACCOUNT",
            help = "Record which account owns the app's developer app",
            long_help = owner_help!(
                "ACCOUNT is `me`, the account of the app's default login or else of its \
                 OAuth1 pair, a numeric user id, or a handle. An empty string forgets the \
                 owner."
            )
        )]
        owner: Option<String>,
    },
    /// Remove a registered app
    #[command(after_help = APPS_REMOVE_HELP)]
    Remove {
        /// App name
        name: String,
        /// Skip the confirmation prompt; required under `--no-interactive`
        #[arg(long)]
        force: bool,
    },
    /// List registered apps
    #[command(after_help = APPS_LIST_HELP)]
    List,
    /// Inspect or set the stored `OAuth2` redirect URI for an app
    #[command(after_help = APPS_REDIRECT_URI_HELP)]
    RedirectUri {
        /// `redirect-uri` subcommand to dispatch (`get` or `set`).
        #[command(subcommand)]
        command: RedirectUriCommands,
    },
}

/// `auth apps redirect-uri` subcommands.
#[derive(Subcommand, Debug)]
pub enum RedirectUriCommands {
    /// Show the effective redirect URI, its source, and the stored value
    #[command(after_help = REDIRECT_URI_GET_HELP)]
    Get {
        /// App name (defaults to the configured default app)
        #[arg(value_name = "NAME")]
        name: Option<String>,
    },
    /// Set the stored redirect URI for an app (empty string clears)
    #[command(after_help = REDIRECT_URI_SET_HELP)]
    Set {
        /// App name
        #[arg(value_name = "NAME")]
        name: String,
        /// Redirect URI (https or http on loopback)
        #[arg(value_name = "URI")]
        uri: String,
    },
}
