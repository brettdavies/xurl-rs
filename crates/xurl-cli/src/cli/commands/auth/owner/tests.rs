//! The sign-in question and what `--owner` reads, over an owners file in a
//! temporary directory with scripted answers.

use std::io::Cursor;
use std::path::PathBuf;

use tempfile::TempDir;
use xdk::store::{AppOwners, TokenStore};

use super::{OwnerArg, Question, ask, keys_of};
use crate::cli::ColorChoice;
use crate::cli::commands::auth::StoredAccountEntry;
use crate::cli::output::{OutputConfig, OutputFormat};

const APP: &str = "work";

struct World {
    dir: TempDir,
    store: TokenStore,
}

impl World {
    fn new() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let mut store = TokenStore::new_with_path(&dir.path().join(".xurl").to_string_lossy());
        store.add_app(APP, "CLIENT-ID", "SECRET").expect("add app");
        Self { dir, store }
    }

    fn store_file(&self) -> PathBuf {
        self.dir.path().join(".xurl")
    }

    fn owners(&self) -> AppOwners {
        AppOwners::beside(&self.store_file())
    }

    fn question(&self, user_id: &str, username: &str) -> Question {
        Question {
            app: APP.to_string(),
            keys: keys_of(&self.store, APP).expect("keys"),
            user_id: user_id.to_string(),
            account: StoredAccountEntry {
                login: None,
                user_id: Some(user_id.to_string()),
                username: Some(username.to_string()),
                display_name: None,
            },
            named_as: "me".to_string(),
            prices: Some(("$0.001".to_string(), "$0.005 to $0.010".to_string())),
        }
    }

    fn owner(&self) -> Option<String> {
        let keys = keys_of(&self.store, APP).expect("keys");
        self.owners().owner(APP, &keys).map(str::to_string)
    }
}

/// Whether the question recorded an owner, and what it wrote, when the answer
/// read is `answer`.
fn asked(
    owners: &mut AppOwners,
    question: Question,
    can_prompt: bool,
    answer: &str,
) -> (bool, String) {
    let out = OutputConfig::new(OutputFormat::Text, false, false, ColorChoice::Never);
    let mut stderr = Vec::new();
    let recorded = ask(
        owners,
        question,
        can_prompt,
        &out,
        &mut Cursor::new(answer.as_bytes().to_vec()),
        &mut stderr,
    );
    (
        recorded.is_some(),
        String::from_utf8(stderr).expect("utf-8 text"),
    )
}

#[test]
fn a_no_is_remembered_for_the_account_that_gave_it_and_no_other() {
    let world = World::new();

    let (recorded, alice) = asked(
        &mut world.owners(),
        world.question("42", "alice"),
        true,
        "n\n",
    );
    let (_, alice_again) = asked(
        &mut world.owners(),
        world.question("42", "alice"),
        true,
        "y\n",
    );
    let (_, brett) = asked(
        &mut world.owners(),
        world.question("7", "brett"),
        true,
        "\n",
    );

    assert!(!recorded);
    assert!(
        alice.contains("Does @alice own the X developer app \"work\"?"),
        "{alice}"
    );
    assert!(
        alice.contains("at $0.001 per resource, not $0.005 to $0.010,"),
        "{alice}"
    );
    assert!(
        alice.contains(
            "xr will not ask @alice about \"work\" again. To change it: \
             xr auth apps update work --owner me"
        ),
        "{alice}"
    );
    assert_eq!(alice_again, "");
    assert!(brett.contains("Does @brett own"), "{brett}");
    assert_eq!(world.owner(), None);
}

#[test]
fn a_yes_records_the_owner_and_nothing_asks_again() {
    let world = World::new();

    let (recorded, alice) = asked(
        &mut world.owners(),
        world.question("42", "alice"),
        true,
        "y\n",
    );
    let (_, brett) = asked(
        &mut world.owners(),
        world.question("7", "brett"),
        true,
        "y\n",
    );

    assert!(recorded);
    assert!(
        alice.contains("Recorded @alice as the owner of \"work\"."),
        "{alice}"
    );
    assert_eq!(brett, "");
    assert_eq!(world.owner().as_deref(), Some("42"));
}

#[test]
fn an_end_of_input_keeps_no_answer() {
    let world = World::new();

    let (recorded, first) = asked(&mut world.owners(), world.question("42", "alice"), true, "");
    let (_, next) = asked(
        &mut world.owners(),
        world.question("42", "alice"),
        true,
        "n\n",
    );

    assert!(!recorded);
    assert!(first.contains("Own this app? [y/N]"), "{first}");
    assert!(next.contains("Does @alice own"), "{next}");
}

#[test]
fn a_run_that_cannot_prompt_asks_nothing() {
    let world = World::new();

    let (recorded, printed) = asked(
        &mut world.owners(),
        world.question("42", "alice"),
        false,
        "y\n",
    );

    assert!(!recorded);
    assert_eq!(printed, "");
    assert_eq!(world.owner(), None);
}

#[test]
fn a_question_with_no_cached_prices_names_no_amount() {
    let world = World::new();
    let question = Question {
        prices: None,
        ..world.question("42", "alice")
    };

    let (_, printed) = asked(&mut world.owners(), question, true, "n\n");

    assert!(printed.contains("at its Owned Reads price"), "{printed}");
    assert!(!printed.contains('$'), "{printed}");
}

#[test]
fn a_yes_whose_write_fails_warns_and_names_the_owners_file() {
    let world = World::new();
    let mut owners = world.owners();
    // A directory where the file goes passes the write check and fails the
    // write itself.
    std::fs::create_dir(world.dir.path().join("app-owners.yml")).expect("make the directory");

    let (recorded, printed) = asked(&mut owners, world.question("42", "alice"), true, "y\n");

    assert!(!recorded);
    assert!(
        printed.contains("warning: the owner is not recorded"),
        "{printed}"
    );
    assert!(printed.contains("app-owners.yml"), "{printed}");
}

#[test]
fn an_owner_value_names_an_account_or_is_refused() {
    let parsed = |value: &str| OwnerArg::parse(value).ok();

    assert_eq!(parsed("me"), Some(OwnerArg::Me));
    assert_eq!(
        parsed("2244994945"),
        Some(OwnerArg::Id("2244994945".to_string()))
    );
    assert_eq!(parsed("@jack"), Some(OwnerArg::Handle("@jack".to_string())));
    assert_eq!(parsed(""), Some(OwnerArg::Clear));
    assert_eq!(parsed("not a handle!"), None);
}

#[test]
fn a_username_with_control_characters_reaches_the_terminal_without_them() {
    let world = World::new();
    let hostile = "al\u{1b}[2Jice";

    let (_, declined) = asked(
        &mut world.owners(),
        world.question("42", hostile),
        true,
        "n\n",
    );
    let (recorded, accepted) = asked(
        &mut world.owners(),
        world.question("7", hostile),
        true,
        "y\n",
    );

    assert!(recorded);
    for text in [declined, accepted] {
        assert!(!text.contains('\u{1b}'), "{text:?}");
    }
}
