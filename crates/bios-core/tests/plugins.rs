//! Plugin enzyme files: the three shapes, validation, and that installed entries are seen by the
//! enzyme lookups and cut-site search like table entries.
//!
//! This is its own test binary, so installing plugin enzymes here changes nothing another test
//! file sees. All installations happen once, in `installed()`.

use std::sync::OnceLock;

use bios_core::enzymes::{CleavageStatus, enzymes, find_cut_sites, get_enzyme};
use bios_core::plugins::{EnzymeSpec, install_enzyme_specs, parse_enzyme_file};

fn specs_from(text: &str) -> Result<Vec<EnzymeSpec>, String> {
    parse_enzyme_file(text)
}

fn installed() -> &'static [EnzymeSpec] {
    static SPECS: OnceLock<Vec<EnzymeSpec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        let mut specs = specs_from(
            r#"[
              {"name": "QxaI", "aliases": ["Qxa"], "site": "ACGACGT", "top_cut": 2, "bottom_cut": 5, "type2s": false},
              {"name": "QxRec", "aliases": [], "site": "TTACGA", "top_cut": null, "bottom_cut": null, "type2s": false},
              {"name": "EcoRI", "aliases": ["EcoRI"], "site": "GAATTC", "top_cut": 2, "bottom_cut": 4, "type2s": false}
            ]"#,
        )
        .unwrap();
        specs.extend(
            specs_from("name\tsite\ttop_cut\tbottom_cut\taliases\nQxTSV\tGCTAGC\t1\t5\tQxTs\t\nQxBlunt\tCCCGGG\t3\t3\t\t\nQxNoCut\tAATTCC\t\t\t\t\n")
                .unwrap(),
        );
        specs.extend(
            specs_from(
                "QxTextI ACGACGT cut: 2 5\nQxBluntI CCCGGG blunt\nQxCareI G^AATTC\nQxCareBlunt CCC^GGG blunt\nQxCareOff G^AATTC\nQxRecT ACGTAC\n",
            )
            .unwrap(),
        );
        install_enzyme_specs(&specs, "test-plugin").unwrap();
        specs
    })
}

#[test]
fn all_three_file_shapes_parse_to_the_same_model() {
    let json = r#"[{"name":"BsaI2","aliases":["BsaI2"],"site":"GGTCTC","top_cut":7,"bottom_cut":11,"type2s":true}]"#;
    assert_eq!(
        specs_from(json).unwrap(),
        vec![EnzymeSpec {
            name: "BsaI2".into(),
            aliases: vec!["BsaI2".into()],
            site: "GGTCTC".into(),
            top_cut: Some(7),
            bottom_cut: Some(11),
            type2s: Some(true),
        }]
    );
    let tsv = "name\tsite\ttop_cut\tbottom_cut\tnote\nBsaI2\tGGTCTC\t7\t11\tignored column\n";
    let from_tsv = specs_from(tsv).unwrap();
    assert_eq!(from_tsv[0].top_cut, Some(7));
    assert_eq!(from_tsv[0].bottom_cut, Some(11));
    assert_eq!(from_tsv[0].site, "GGTCTC");

    let comma = "name,site,top_cut,bottom_cut\nXxI,GAATTC,1,5\nYyI,GGATCC,\n";
    let from_csv = specs_from(comma).unwrap();
    assert_eq!(from_csv.len(), 2);
    assert_eq!((from_csv[0].top_cut, from_csv[0].bottom_cut), (Some(1), Some(5)));
    assert_eq!((from_csv[1].top_cut, from_csv[1].bottom_cut), (None, None), "empty offsets are recognition-only");

    let rebase = "RrI GGTCTC cut: 7 11\nSsI CCCGGG blunt\nTtI G^AATTC\nUuI CCC^GGG blunt\nVvI ACGTAC\n";
    let from_text = specs_from(rebase).unwrap();
    assert_eq!(from_text.len(), 5);
    assert_eq!((from_text[0].top_cut, from_text[0].bottom_cut), (Some(7), Some(11)));
    assert_eq!((from_text[1].top_cut, from_text[1].bottom_cut), (Some(3), Some(3)));
    assert_eq!((from_text[2].top_cut, from_text[2].bottom_cut), (Some(1), Some(5)));
    assert_eq!((from_text[3].top_cut, from_text[3].bottom_cut), (Some(3), Some(3)));
    assert_eq!((from_text[4].top_cut, from_text[4].bottom_cut), (None, None));
}

#[test]
fn a_bad_entry_fails_its_file_with_a_reason() {
    for (text, needle) in [
        (r#"[{"name":"A","site":"GXATTC","top_cut":1,"bottom_cut":1}]"#, "IUPAC"),
        (r#"[{"name":"A","site":"GAATTC","top_cut":1}]"#, "both top_cut and bottom_cut"),
        (r#"[{"name":"A","site":"GAATTC","top_cut":1,"bottom_cut":5},{"name":"A","site":"GGATCC","top_cut":1,"bottom_cut":5}]"#, "more than once"),
        ("Aa1 GAATTC cut: 1\n", "cut: needs two offsets"),
        ("Aa1 G^AATTCA\n", "non-palindromic"),
        ("Aa1 GGX cut: 1 1\n", "not an IUPAC"),
    ] {
        let err = parse_enzyme_file(text).unwrap_err();
        assert!(err.contains(needle), "{text}: {err}");
    }
}

#[test]
fn a_plugin_site_the_table_lacks_is_found_and_cut_where_stated() {
    installed();
    let enz = get_enzyme("qxai").expect("canonical name, any case");
    assert_eq!(enz.cleavage_status(), CleavageStatus::Supported);
    assert_eq!(enz.top_snip_offset(), Some(2));
    assert_eq!(enz.bottom_snip_offset(), Some(5));
    assert_eq!(get_enzyme("QXA").map(|e| e.name), Some("QxaI"), "alias resolves");

    let sites = find_cut_sites("TTTACGACGTTTT", &["QxaI"], false);
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].recognition_start, 3);
    assert_eq!(sites[0].top_cut, 5);
    assert_eq!(sites[0].bottom_cut, 8);

    // The reverse strand is searched too for a non-palindromic site.
    let rc = "TTTACGT CGTAAA".replace(' ', "");
    let sites = find_cut_sites(&rc, &["Qxa"], true);
    assert_eq!(sites.len(), 1, "{sites:?}");
}

#[test]
fn a_plugin_entry_replaces_a_table_entry_of_the_same_name() {
    installed();
    let ecori = get_enzyme("EcoRI").unwrap();
    assert_eq!(ecori.top_snip_offset(), Some(2), "the plugin's offsets win over the table's 1/5");
    assert_eq!(ecori.bottom_snip_offset(), Some(4));
    let cuts = find_cut_sites("AAGAATTCT", &["EcoRI"], false);
    assert_eq!(cuts[0].top_cut, 4);
    assert_eq!(cuts[0].bottom_cut, 6);
}

#[test]
fn a_recognition_only_entry_never_becomes_a_cut() {
    installed();
    let rec = get_enzyme("QxRec").expect("recognition-only enzyme is listed");
    assert_eq!(rec.cleavage_status(), CleavageStatus::Unverified);
    assert!(rec.top_snip_offset().is_none());
    assert_eq!(rec.site, "TTACGA");
    assert!(find_cut_sites("GGTTACGAGG", &["QxRec"], false).is_empty());
    assert_eq!(get_enzyme("QxNoCut").unwrap().cleavage_status(), CleavageStatus::Unverified);

    let tsv_rec = get_enzyme("QxRecT").unwrap();
    assert_eq!(tsv_rec.cleavage_status(), CleavageStatus::Unverified, "REBASE line with just a name and site");
}

#[test]
fn tsv_and_text_entries_behave_like_table_enzymes() {
    installed();
    assert_eq!(get_enzyme("QxTs").unwrap().name, "QxTSV");
    assert_eq!(get_enzyme("QxBlunt").unwrap().top_snip_offset(), Some(3));
    let blunt = find_cut_sites("AACCCGGGTT", &["QxBlunt"], false);
    assert_eq!((blunt[0].top_cut, blunt[0].bottom_cut), (5, 5));
    let text_blunt = find_cut_sites("AACCCGGGTT", &["QxBluntI"], false);
    assert_eq!((text_blunt[0].top_cut, text_blunt[0].bottom_cut), (5, 5));
    let caret = find_cut_sites("AAGAATTCT", &["QxCareOff"], false);
    assert_eq!((caret[0].top_cut, caret[0].bottom_cut), (3, 7));
    // The table's own enzymes are still there after the plugin entries were installed.
    assert!(enzymes().len() > bios_core::enzymes_data::ENZYME_TABLE.len());
    assert_eq!(get_enzyme("BsaI").unwrap().top_snip_offset(), Some(7));
}
