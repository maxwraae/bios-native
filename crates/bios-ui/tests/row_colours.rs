//! The colour of a feature's bar in the rows, as the web app's `colorForFeature` gives it: the
//! key's role first, and the name only for a feature that would otherwise be neutral.

use bios_core::{Feature, Strand};
use bios_ui::theme::{feature_bar_color, feature_color, has_word, hex, row_feature_color};

#[test]
fn a_word_is_matched_whole() {
    assert!(has_word("eblock for new intron", &["intron"]));
    assert!(has_word("sv40 poly a signal", &["poly a"]));
    assert!(has_word("e-block 2", &["e-block"]));
    assert!(!has_word("eblock_for_new_intron", &["intron"]), "an underscore is part of a word");
    assert!(!has_word("introns", &["intron"]));
    assert!(!has_word("", &["intron"]));
}

#[test]
fn a_role_is_kept_and_only_a_neutral_feature_is_named_into_a_colour() {
    let structural = feature_color("misc_feature");
    assert_eq!(row_feature_color("enhancer", "CMV enhancer"), feature_color("enhancer"));
    assert_eq!(row_feature_color("CDS", "stop"), feature_color("CDS"), "a name never repaints genuine biology");
    assert_eq!(row_feature_color("misc_feature", "eblock for new intron"), hex(0x5f7e9b), "scaffolding first, though it holds \"intron\"");
    assert_eq!(row_feature_color("misc_feature", "gibson homology"), hex(0x5f7e9b));
    assert_eq!(row_feature_color("misc_feature", "Exon"), feature_color("CDS"));
    assert_eq!(row_feature_color("misc_feature", "chimeric intron"), hex(0x6fae7f));
    assert_eq!(row_feature_color("misc_feature", "stop"), hex(0x565b66));
    assert_eq!(row_feature_color("rep_origin", "ori"), structural);
    assert_eq!(row_feature_color("misc_feature", "linker"), structural);
}

/// WHAT A FEATURE WAS SAID TO BE BEATS A GUESS FROM ITS NAME.
///
/// A join's name has to fit inside its own bar, so four Golden Gate fusion sites are named by
/// their bases (`GGAG`) and a Gibson arm by its length and heat (`overlap · 26 bp · 65.2 °C`).
/// Guessing from the name made those two different colours — the keyword "overlap" is in one and
/// not the other — which said there were two kinds of thing where there is one. The plan states
/// `scaffold` on every join it makes, and that is what decides.
#[test]
fn a_stated_category_decides_the_colour_and_a_name_never_overrides_it() {
    let bar = |name: &str, notes: Vec<String>| Feature {
        name: name.to_string(),
        kind: "misc_feature".to_string(),
        start: 0,
        end: 3,
        strand: Strand::Forward,
        segments: Vec::new(),
        notes: if notes.is_empty() { Vec::new() } else { vec![("note".to_string(), notes)] },
        start_fuzzy: None,
        end_fuzzy: None,
        location_operator: None,
        location_unsupported: None,
    };
    let said = |category: &str| bar("GGAG", vec![format!("bios-category: {category}")]);
    let scaffold = hex(0x5f7e9b);
    assert_eq!(feature_bar_color(&said("scaffold")), scaffold, "a join named by its own bases is still scaffolding");

    // And a long arm, whose name does hold the keyword, draws exactly the same.
    let mut arm = said("scaffold");
    arm.name = "overlap \u{b7} 26 bp \u{b7} 65.2 \u{b0}C".to_string();
    assert_eq!(feature_bar_color(&arm), scaffold, "the same thing, whatever length of name fits its bar");

    // What was said wins over the key, which is the point of saying it.
    assert_eq!(feature_bar_color(&said("promoter")), feature_color("promoter"));

    // With nothing said, nothing changes: the key's role, then the name.
    assert_eq!(feature_bar_color(&bar("GGAG", Vec::new())), feature_color("misc_feature"));
    let empty = said("   ");
    assert_eq!(feature_bar_color(&empty), feature_color("misc_feature"), "an empty category says nothing");
}
