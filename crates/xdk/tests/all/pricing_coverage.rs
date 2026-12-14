//! Every declared endpoint names the rows X bills it under, or says X lists none.

use xdk::api::auth_matrix::SHORTCUT_TEMPLATES;
use xdk::api::pricing::{RateCard, endpoint_rows, owned_include_endpoints};

const FIXTURE: &[u8] = include_bytes!("../fixtures/x-api-rates.json");

fn fixture_card() -> RateCard {
    RateCard::parse(FIXTURE).expect("the fixture rate card parses")
}

#[test]
fn every_declared_endpoint_has_a_pricing_row_or_is_marked_unpriced() {
    let unclassified: Vec<String> = SHORTCUT_TEMPLATES
        .iter()
        .filter(|(method, path)| endpoint_rows(method, path).is_none())
        .map(|(method, path)| format!("  - {method} {path}"))
        .collect();

    assert!(
        unclassified.is_empty(),
        "endpoints the pricing table does not classify:\n{}\n\
         Cause: a SHORTCUT_TEMPLATES row was added without a pricing row.\n\
         Fix: add each endpoint to TABLE in crates/xdk/src/api/pricing/rows.rs, under the row \
         X's pricing page names for it, or `Nothing` when the page lists none.",
        unclassified.join("\n")
    );
}

#[test]
fn every_row_the_table_names_is_in_the_fixture_card_with_that_unit() {
    let card = fixture_card();
    let wrong: Vec<String> = SHORTCUT_TEMPLATES
        .iter()
        .flat_map(|(method, path)| {
            endpoint_rows(method, path)
                .unwrap_or_default()
                .into_iter()
                .filter(|(row, unit)| card.rate(row).is_none_or(|rate| rate.unit != *unit))
                .map(move |(row, unit)| {
                    format!("  - {method} {path}: {row:?} per {}", unit.as_str())
                })
        })
        .collect();

    assert!(
        wrong.is_empty(),
        "pricing rows the fixture card does not hold, or holds under another unit:\n{}\n\
         Cause: a row name in the table does not match X's pricing page.\n\
         Fix: spell the row in crates/xdk/src/api/pricing/rows.rs as \
         crates/xdk/tests/fixtures/x-api-rates.json does.",
        wrong.join("\n")
    );
}

#[test]
fn every_owned_reads_endpoint_in_the_card_is_a_declared_read() {
    let card = fixture_card();
    let undeclared: Vec<String> = card
        .owned_endpoints()
        .filter(|owned| !SHORTCUT_TEMPLATES.contains(&("GET", owned)))
        .map(|owned| format!("  - GET {owned}"))
        .collect();

    assert!(
        undeclared.is_empty(),
        "Owned Reads endpoints no declared endpoint matches:\n{}\n\
         Cause: the card names the endpoint in a notation the spec's template does not use, so \
         every owned read of it would be priced at the higher row.\n\
         Fix: write it in crates/xdk/tests/fixtures/x-api-rates.json as the SHORTCUT_TEMPLATES \
         row in crates/xdk/build.rs spells the path.",
        undeclared.join("\n")
    );
}

#[test]
fn every_read_whose_includes_take_the_owned_price_is_an_owned_read() {
    let card = fixture_card();
    let owned: Vec<&str> = card.owned_endpoints().collect();
    let unowned: Vec<String> = owned_include_endpoints()
        .iter()
        .filter(|endpoint| !owned.contains(&endpoint.path))
        .map(|endpoint| format!("  - {} {}", endpoint.method, endpoint.path))
        .collect();

    assert!(
        unowned.is_empty(),
        "OWNED_INCLUDES endpoints the card's Owned Reads lack:\n{}\n\
         Cause: the list names a read X does not price as an owned read, so its data takes the \
         normal price and its includes the owned one.\n\
         Fix: correct OWNED_INCLUDES in crates/xdk/src/api/pricing/rows.rs.",
        unowned.join("\n")
    );
}
