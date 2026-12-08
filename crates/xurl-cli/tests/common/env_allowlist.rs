//! The tests that must set, remove, or read a process variable, because they
//! prove the process read itself works. `env_mutation_guard` holds the suite to
//! these lists. Adding an entry is a deliberate, reviewable act.

use super::Allowed;

/// Every sanctioned process-environment mutation in the integration suite.
pub const MUTATIONS: &[Allowed] = &[
    Allowed {
        file: "crates/xdk/tests/isolated/auth_tests.rs",
        test: "test_redirect_uri_env_wins_via_new_with_store_path",
        reason: "proves the env-reading Auth constructor shim still reads the process",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/auth_tests.rs",
        test: "get_bearer_token_header_reads_real_env",
        reason: "proves XURL_BEARER_TOKEN reaches Auth through the process-reading path",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/api_tests.rs",
        test: "test_from_env_without_client_id_builds_a_store_backed_client",
        reason: "Client::from_env's contract is reading the environment",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_config_defaults",
        reason: "Config::new's contract is reading the environment",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_config_from_env_all",
        reason: "Config::new's contract is reading the environment",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_new_matches_from_overrides_for_every_value",
        reason: "the edge proof that the process path and the injected path agree",
    },
    Allowed {
        file: "crates/xurl-cli/tests/isolated/parse_command_tests.rs",
        test: "a_false_variable_unbinds_its_flag_and_a_true_one_keeps_the_binding",
        reason: "parse::command's contract is reading the process's variables, once",
    },
    Allowed {
        file: "crates/xdk/src/config/mod.rs",
        test: "resolve_redirect_uri_env_wins",
        reason: "proves the resolve_redirect_uri wrapper reads REDIRECT_URI from the process",
    },
    Allowed {
        file: "crates/xdk/src/config/mod.rs",
        test: "resolve_redirect_uri_stored_when_no_env",
        reason: "the wrapper's unset-variable leg, which needs the variable actually unset",
    },
    Allowed {
        file: "crates/xdk/src/config/mod.rs",
        test: "resolve_redirect_uri_default_fallback",
        reason: "the wrapper's no-env no-stored leg, which needs the variable actually unset",
    },
];

/// Every sanctioned process-environment read in the integration suite.
pub const READS: &[Allowed] = &[
    Allowed {
        file: "crates/xdk/tests/isolated/auth_tests.rs",
        test: "test_redirect_uri_env_wins_via_new_with_store_path",
        reason: "proves the env-reading Auth constructor shim still reads the process",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/auth_tests.rs",
        test: "get_bearer_token_header_reads_real_env",
        reason: "proves XURL_BEARER_TOKEN reaches Auth through the process-reading path",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_config_defaults",
        reason: "Config::new's contract is reading the environment",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_config_from_env_all",
        reason: "Config::new's contract is reading the environment",
    },
    Allowed {
        file: "crates/xdk/tests/all/config_tests.rs",
        test: "test_config_default_trait",
        reason: "Config's Default delegates to Config::new, which reads the environment",
    },
    Allowed {
        file: "crates/xdk/tests/isolated/config_tests.rs",
        test: "test_new_matches_from_overrides_for_every_value",
        reason: "the edge proof that the process path and the injected path agree",
    },
    Allowed {
        file: "crates/xdk/tests/all/live_smoke.rs",
        test: "live_client",
        reason: "the release gate runs as the operator, with the operator's configuration",
    },
];
