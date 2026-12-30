//! `order_sheet` through `Session::execute`: the table of DNA to order, made from a design in a
//! plasmid and from a pair of oligos given by hand, in all three shapes (TSV, `.xlsx`, chat text).
//!
//! The numbers are checked against the places they come from, not against this command's own
//! output: the bases at 379..395 of pUC19 (GenBank L09137), and the Tm formula the rest of Bios
//! uses ([`bios_core::seq::tm`], nearest-neighbour, SantaLucia 1998).

use std::io::Read;
use std::path::Path;

use bios_core::seq::{self, DNA_TM_DEFAULTS};
use bios_engine::Session;
use bios_project::{Actor, Project, Who};
use serde_json::{Value, json};

fn session() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Lab"), "Lab").unwrap();
    (dir, Session::new(project, Who { actor: Actor::Agent, source: "test".into(), session: None }))
}

/// A session holding the pUC19 fixture, as an agent importing it would have.
fn with_puc19() -> (tempfile::TempDir, Session) {
    let (dir, s) = session();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bios-core/tests/fixtures/pUC19.gb").display().to_string();
    s.execute("import_plasmid", &json!({ "file": file })).unwrap();
    (dir, s)
}

/// One file's bytes out of a zipped `.xlsx`, read the way a spreadsheet reads it: through the
/// central directory, then through the entry's own deflate stream.
fn zip_part(zip: &[u8], wanted: &str) -> String {
    let u32_at = |b: &[u8], at: usize| -> u32 { u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) };
    let u16_at = |b: &[u8], at: usize| -> usize { usize::from(u16::from_le_bytes([b[at], b[at + 1]])) };
    let end = zip.len() - 22;
    let count = u16_at(zip, end + 10);
    let mut at = u32_at(zip, end + 16) as usize;
    for _ in 0..count {
        let packed = u32_at(zip, at + 20) as usize;
        let name_len = u16_at(zip, at + 28);
        let name = String::from_utf8_lossy(&zip[at + 46..at + 46 + name_len]).into_owned();
        let local = u32_at(zip, at + 42) as usize;
        if name == wanted {
            let data_at = local + 30 + u16_at(zip, local + 26) + u16_at(zip, local + 28);
            let mut text = String::new();
            flate2::read::DeflateDecoder::new(&zip[data_at..data_at + packed]).read_to_string(&mut text).unwrap();
            return text;
        }
        at += 46 + name_len;
    }
    panic!("{wanted} is not in the workbook");
}

/// A cell's value from a sheet's XML, by its address: what a spreadsheet shows.
fn cell(sheet: &str, address: &str) -> String {
    let cell = sheet.split("<c ").find(|c| c.starts_with(&format!("r=\"{address}\""))).unwrap_or_else(|| panic!("no cell {address}"));
    if let Some(rest) = cell.split("<v>").nth(1) {
        return rest.split("</v>").next().unwrap_or("").to_string();
    }
    let inner = cell.split("<t xml:space=\"preserve\">").nth(1).unwrap_or("");
    inner
        .split("</t>")
        .next()
        .unwrap_or("")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[test]
fn a_design_is_taken_out_of_the_plasmid_and_its_tail_is_part_of_the_tube() {
    let (_dir, s) = with_puc19();
    let out = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "name": "pUC19 M13 fwd", "start": 379, "len": 17, "tail_5": "ggatcc" })).unwrap();
    assert_eq!(out["columns"], json!(["name", "sequence", "length", "overhang/tail", "tm", "scale"]));
    let row = &out["rows"][0];
    // pUC19's own bases at 379..395, read 5' to 3' off the top strand, with the tail in front of
    // them — and the tail is uppercased, because a tube is ordered in capitals.
    assert_eq!(row["sequence"], json!("GGATCCGTAAAACGACGGCCAGT"));
    assert_eq!(row["length"], json!(23));
    assert_eq!(row["overhang/tail"], json!("5' GGATCC"));
    assert_eq!(row["scale"], json!(25.0));
    // The Tm is the estimate the rest of Bios uses, over the whole ordered sequence.
    let want = seq::tm("GGATCCGTAAAACGACGGCCAGT", DNA_TM_DEFAULTS.concentration_nm, DNA_TM_DEFAULTS.sodium_mm).unwrap();
    assert_eq!(row["tm"], json!((want * 10.0).round() / 10.0));
    assert!(out["text"].as_str().unwrap().contains("pUC19 M13 fwd  23 bp"));
    assert!(out["text"].as_str().unwrap().contains("GGATCCGTAAAACGACGGCCAGT"), "a 23-base oligo is short enough to read out");
}

#[test]
fn a_pair_given_by_hand_keeps_its_tails_its_overhang_and_its_own_scale() {
    let (_dir, s) = session();
    let out = s
        .execute(
            "order_sheet",
            &json!({ "pieces": [
                { "name": "900F cloning fwd", "sequence": "ACGTACGTACGTACGTACGT", "tail_5": "GGATCC" },
                { "name": "900R cloning rev", "sequence": "TTGGCCAA TTGGCCAA", "tail_3": "ACTAGT", "overhang": "3' TTAA", "scale": 10 },
            ]}),
        )
        .unwrap();
    let rows = out["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["sequence"], json!("GGATCCACGTACGTACGTACGTACGT"));
    assert_eq!(rows[0]["length"], json!(26));
    assert_eq!(rows[0]["scale"], json!(25.0), "the default scale is stated");
    // Whitespace inside an oligo is not a base; it is dropped, and the tail follows the piece.
    assert_eq!(rows[1]["sequence"], json!("TTGGCCAATTGGCCAAACTAGT"));
    assert_eq!(rows[1]["length"], json!(22));
    assert_eq!(rows[1]["overhang/tail"], json!("3' ACTAGT / overhang 3' TTAA"));
    assert_eq!(rows[1]["scale"], json!(10.0));
    assert_eq!(out["scale_nmol"], Value::Null, "two scales are not one scale");
}

#[test]
fn a_piece_may_take_its_bases_out_of_a_plasmid_on_either_strand() {
    let (_dir, s) = with_puc19();
    let out = s
        .execute(
            "order_sheet",
            &json!({ "pieces": [
                { "name": "M13 fwd", "plasmid": "pUC19", "start": 379, "len": 17 },
                { "name": "M13 rev", "plasmid": "pUC19", "start": 379, "len": 17, "strand": "reverse" },
            ]}),
        )
        .unwrap();
    let rows = out["rows"].as_array().unwrap();
    assert_eq!(rows[0]["sequence"], json!("GTAAAACGACGGCCAGT"));
    // The bottom strand read 5' to 3' is what the tube holds, so it is the reverse complement.
    assert_eq!(rows[1]["sequence"], json!(seq::revcomp("GTAAAACGACGGCCAGT")));
    assert_eq!(rows[1]["overhang/tail"], json!(""));
}

#[test]
fn the_tsv_pastes_as_six_columns_with_a_header() {
    let (_dir, s) = session();
    let out = s.execute("order_sheet", &json!({ "pieces": [{ "name": "p1", "sequence": "ACGTACGTACGT" }] })).unwrap();
    let tsv = out["tsv"].as_str().unwrap();
    let lines: Vec<&str> = tsv.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "name\tsequence\tlength\toverhang/tail\ttm\tscale");
    let cells: Vec<&str> = lines[1].split('\t').collect();
    assert_eq!(cells.len(), 6, "a spreadsheet reads one column per tab");
    assert_eq!(cells[0], "p1");
    assert_eq!(cells[1], "ACGTACGTACGT");
    assert_eq!(cells[2], "12");
    assert_eq!(cells[3], "");
    assert_eq!(cells[5], "25");
}

#[test]
fn the_workbook_comes_back_as_bytes_a_caller_can_save() {
    let (_dir, s) = with_puc19();
    let out = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "name": "pUC19 M13 fwd", "start": 379, "len": 17, "tail_5": "GGATCC" })).unwrap();
    let bytes = base64_to_bytes(out["xlsx"]["base64"].as_str().unwrap());
    assert_eq!(bytes.len(), out["xlsx"]["bytes"].as_u64().unwrap() as usize);
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert!(bytes.windows(4).any(|w| w == b"PK\x01\x02"), "a zip: the central directory is there");
}

#[test]
fn the_workbook_reads_back_cell_by_cell() {
    let (_dir, s) = with_puc19();
    let out = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "name": "pUC19 M13 fwd", "start": 379, "len": 17, "tail_5": "GGATCC" })).unwrap();
    let base64 = out["xlsx"]["base64"].as_str().unwrap();
    let bytes = base64_to_bytes(base64);
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let sheet = zip_part(&bytes, "xl/worksheets/sheet1.xml");
    assert_eq!(cell(&sheet, "A1"), "name");
    assert_eq!(cell(&sheet, "B1"), "sequence");
    assert_eq!(cell(&sheet, "D1"), "overhang/tail");
    assert_eq!(cell(&sheet, "F1"), "scale");
    assert_eq!(cell(&sheet, "A2"), "pUC19 M13 fwd");
    assert_eq!(cell(&sheet, "B2"), "GGATCCGTAAAACGACGGCCAGT");
    assert_eq!(cell(&sheet, "C2"), "23");
    assert_eq!(cell(&sheet, "D2"), "5' GGATCC");
    assert_eq!(cell(&sheet, "F2"), "25");
    assert!(sheet.contains("state=\"frozen\""), "the header row stays on screen");
    // A name that could be read as a number stays text: the row is still one row.
    assert!(sheet.contains("<row r=\"2\">") && !sheet.contains("<row r=\"3\">"));
}

/// Base64, decoded here rather than through a dependency: the test reads the very bytes the answer
/// carries, so what a caller saves is what this checks.
fn base64_to_bytes(text: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for c in text.chars().filter(|c| *c != '=' && !c.is_whitespace()) {
        let value = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".find(c).unwrap() as u32;
        bits = (bits << 6) | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xff).unwrap());
        }
    }
    out
}

#[test]
fn a_piece_that_is_not_dna_is_refused_in_words_a_caller_can_act_on() {
    let (_dir, s) = session();
    // A protein, not a tube.
    let protein = s.execute("order_sheet", &json!({ "pieces": [{ "name": "GFP", "sequence": "MVSKGEELFTGVVPILVELDGDVNGHKFSVSG" }] })).unwrap_err();
    assert!(protein.0.contains("not DNA"), "{}", protein.0);
    assert!(protein.0.contains('K'), "it names the base that is not one: {}", protein.0);
    // An ambiguous base where a base is expected.
    let ambiguous = s.execute("order_sheet", &json!({ "pieces": [{ "name": "fwd", "sequence": "ACGTACGTNNNN" }] })).unwrap_err();
    assert!(ambiguous.0.contains("not DNA") && ambiguous.0.contains('N'), "{}", ambiguous.0);
    // A tail that is not bases either.
    let bad_tail = s.execute("order_sheet", &json!({ "pieces": [{ "name": "fwd", "sequence": "ACGTACGTACGT", "tail_5": "GGATCX" }] })).unwrap_err();
    assert!(bad_tail.0.contains("not a DNA base"), "{}", bad_tail.0);
    // Nothing to order at all.
    let nothing = s.execute("order_sheet", &json!({})).unwrap_err();
    assert!(nothing.0.contains("nothing to order"), "{}", nothing.0);
    // A piece with neither bases nor a plasmid to take them from.
    let nowhere = s.execute("order_sheet", &json!({ "pieces": [{ "name": "fwd" }] })).unwrap_err();
    assert!(nowhere.0.contains("no `sequence` and no `plasmid`"), "{}", nowhere.0);
}

#[test]
fn a_range_that_is_not_on_the_plasmid_is_refused() {
    let (_dir, s) = with_puc19();
    // Past the end of a 2,686-base plasmid.
    let out_of_range = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 2700, "len": 10 })).unwrap_err();
    // And a length longer than the plasmid itself.
    let too_long = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 1, "len": 3000 })).unwrap_err();
    assert!(too_long.0.contains("longer than the plasmid"), "{}", too_long.0);
    assert!(out_of_range.0.contains("is not on this plasmid"), "{}", out_of_range.0);
    assert!(out_of_range.0.contains("2686"), "it says how long the plasmid is: {}", out_of_range.0);
    // start after end is a range through the origin on a circular plasmid, and is read as one.
    let through_origin = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 2680, "end": 10 })).unwrap();
    assert_eq!(through_origin["rows"][0]["length"], json!(17), "2680..2686 then 1..10");
    // On a linear plasmid a start after the end is not a range at all, and says so.
    let version = s.execute("read_plasmid", &json!({ "plasmid": "pUC19" })).unwrap()["version"].as_str().unwrap().to_string();
    s.execute("set_topology", &json!({ "plasmid": "pUC19", "version": version, "circular": false })).unwrap();
    let backwards = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 400, "end": 300 })).unwrap_err();
    assert!(backwards.0.contains("start after end"), "{}", backwards.0);
    let no_range = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "name": "design" })).unwrap_err();
    assert!(no_range.0.contains("give `start` with `end`"), "{}", no_range.0);
    let no_plasmid = s.execute("order_sheet", &json!({ "plasmid": "nope", "start": 1, "end": 10 })).unwrap_err();
    assert!(no_plasmid.0.contains("no plasmid called"), "{}", no_plasmid.0);
}

#[test]
fn saving_the_workbook_is_refused_when_a_file_of_that_name_is_already_there() {
    let (dir, s) = with_puc19();
    let file = dir.path().join("Lab").join("order.xlsx");
    std::fs::write(&file, b"something else").unwrap();
    let refused = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 1, "len": 20, "path": "order.xlsx" })).unwrap_err();
    assert!(refused.0.contains("already there"), "{}", refused.0);
    assert_eq!(std::fs::read(&file).unwrap(), b"something else", "the file that was there is untouched");
    // With no path at all nothing is written anywhere: the workbook comes back in the answer and
    // the project folder is exactly as it was.
    let (dir2, s2) = with_puc19();
    let out = s2.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 1, "len": 20 })).unwrap();
    assert!(out["xlsx"].get("path").is_none(), "no file is named when none was asked for");
    assert!(out["xlsx"]["base64"].as_str().unwrap().starts_with("UEsDBB"), "the workbook still comes back");
    let entries: Vec<String> =
        std::fs::read_dir(dir2.path().join("Lab")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(!entries.iter().any(|e| e.ends_with(".xlsx")), "nothing was written: {entries:?}");
}

#[test]
fn saving_the_workbook_lands_the_file_in_the_project() {
    let (dir, s) = with_puc19();
    let out = s.execute("order_sheet", &json!({ "plasmid": "pUC19", "start": 379, "len": 17, "path": "order.xlsx" })).unwrap();
    let file = dir.path().join("Lab").join("order.xlsx");
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(bytes.len(), out["xlsx"]["bytes"].as_u64().unwrap() as usize);
    // What was saved is the table, not an empty workbook.
    let sheet = zip_part(&bytes, "xl/worksheets/sheet1.xml");
    assert_eq!(cell(&sheet, "A2"), "pUC19");
    assert_eq!(cell(&sheet, "B2"), "GTAAAACGACGGCCAGT");
    assert_eq!(cell(&sheet, "C2"), "17");
}
