//! With no plugin enzymes installed, every enzyme answer is exactly the built-in table's.
//!
//! Its own test binary: nothing in this process ever calls `install_plugin_enzymes`.

use bios_core::enzyme_list::enzyme_rows;
use bios_core::enzymes::{CleavageStatus, enzymes, find_cut_sites, get_enzyme};
use bios_core::enzymes_data::ENZYME_TABLE;

#[test]
fn without_plugins_the_table_is_the_table() {
    assert_eq!(enzymes().len(), ENZYME_TABLE.len());
    assert!(enzymes().iter().zip(ENZYME_TABLE).all(|(a, b)| a == b));
    assert_eq!(get_enzyme("EcoRI").map(|e| (e.top_snip_offset(), e.bottom_snip_offset())), Some((Some(1), Some(5))));
    assert_eq!(get_enzyme("BsaI").map(|e| e.cleavage_status()), Some(CleavageStatus::Supported));
    assert!(get_enzyme("QxaI").is_none());
    let sites = find_cut_sites("AAGAATTCTTTGGTCTCAAAGGG", &["EcoRI", "BsaI"], false);
    assert_eq!(sites.iter().map(|s| (s.enzyme, s.top_cut, s.bottom_cut)).collect::<Vec<_>>(), vec![("EcoRI", 3, 7), ("BsaI", 18, 22)]);
    assert_eq!(enzyme_rows("AAGAATTCTTTGGTCTCAAAGGG", false).len(), ENZYME_TABLE.len());
}
