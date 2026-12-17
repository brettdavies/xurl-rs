//! The skill's frontmatter names, in `metadata.xr-version`, the `xr` version it
//! documents, and an install carries that file unchanged, so it has to be the
//! crate's own version.

use crate::common;

const SKILL_MD: &str = "crates/xurl-cli/skills/xurl-rs/SKILL.md";

#[derive(serde::Deserialize)]
struct Frontmatter {
    metadata: Metadata,
}

#[derive(serde::Deserialize)]
struct Metadata {
    #[serde(rename = "xr-version")]
    xr_version: String,
}

fn versions_match(skill: &str, crate_version: &str) -> Result<(), String> {
    let yaml = skill
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(frontmatter, _)| frontmatter)
        .ok_or_else(|| format!("{SKILL_MD} has no frontmatter"))?;
    let frontmatter: Frontmatter = serde_saphyr::from_str(yaml)
        .map_err(|e| format!("{SKILL_MD} frontmatter lacks metadata.xr-version: {e}"))?;
    let named = frontmatter.metadata.xr_version;
    if named == crate_version {
        return Ok(());
    }
    Err(format!(
        "{SKILL_MD} names xr {named} in metadata.xr-version, and the xurl-rs crate is \
         {crate_version}. Bump the frontmatter with the crate: RELEASES.md § \"Version carriers\", step 1."
    ))
}

#[test]
fn the_skill_names_the_version_of_the_crate_that_carries_it() {
    let path = common::workspace_root().join(SKILL_MD);
    let skill = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} must be readable: {e}", path.display()));
    if let Err(message) = versions_match(&skill, env!("CARGO_PKG_VERSION")) {
        panic!("{message}");
    }
}

#[test]
fn a_frontmatter_version_other_than_the_crates_names_both() {
    let skill = "---\nname: xurl-rs\nmetadata:\n  xr-version: \"0.0.1\"\n---\nbody\n";
    let message = versions_match(skill, "4.11.0").expect_err("the versions differ");
    assert!(message.contains("0.0.1"), "{message}");
    assert!(message.contains("4.11.0"), "{message}");
}

#[test]
fn a_frontmatter_without_the_version_fails() {
    for skill in [
        "---\nname: xurl-rs\n---\nbody\n",
        "---\nname: xurl-rs\nmetadata:\n  other: \"x\"\n---\nbody\n",
        "no frontmatter\n",
    ] {
        assert!(versions_match(skill, "4.11.0").is_err(), "{skill:?}");
    }
}
