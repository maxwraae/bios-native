//! A spreadsheet file, written from tables: the order of DNA to send a supplier, opened in Excel
//! or Numbers rather than typed out by hand.
//!
//! An `.xlsx` file is a zip of small XML parts, and [`crate::zip_write`] writes the zip. This
//! writes the parts a spreadsheet needs and nothing else: the sheets, the workbook, and the styles
//! the header row uses for its bold face. No shared-string table (the files are small), no theme,
//! no formulas, no dates, no macros.
//!
//! Every cell is typed as it is given: [`Cell::Text`] becomes an inline string, so `001` stays
//! `001` and the letters of a sequence are never read as a formula, while [`Cell::Number`] is
//! written as a number, so a person can sort an order by Tm or add up lengths in the program. The
//! header row is always text and stays on screen while the rest scrolls.
//!
//! [`crate::build::workbook`] writes the same file from its own rows; both go through
//! [`sheets`], so the crate has one workbook writer and not two.

use crate::zip_write::zip;

/// One cell of a table. The caller decides what a value is; this writes it as that.
#[derive(Clone, Copy, Debug)]
pub enum Cell<'a> {
    /// Words: a name, a sequence, an overhang. Written as text, never read as a number.
    Text(&'a str),
    /// A number: a length, a Tm, a scale.
    Number(f64),
    /// Nothing said: an empty cell.
    Blank,
}

impl<'a> From<&'a str> for Cell<'a> {
    fn from(text: &'a str) -> Self {
        Cell::Text(text)
    }
}

impl From<f64> for Cell<'_> {
    fn from(number: f64) -> Self {
        Cell::Number(number)
    }
}

/// One sheet: its tab's name, its column headings, and its rows under them.
pub struct Sheet<'a> {
    pub name: &'a str,
    /// The row above the data, written in a bold face and held on screen while the rest scrolls.
    /// Empty when the caller's own first row is the header.
    pub header: &'a [&'a str],
    pub rows: &'a [Vec<Cell<'a>>],
    /// How wide each column opens, in characters, for a caller that knows better than the longest
    /// cell in it does (a sequence column wants a fixed width). Short of a column, the rest are
    /// sized from what they hold.
    pub widths: &'a [u32],
}

/// The bytes of an `.xlsx` file holding `sheet`.
pub fn sheet(sheet: &Sheet<'_>) -> Result<Vec<u8>, String> {
    let parts = parts(std::slice::from_ref(sheet))?;
    let files: Vec<(&str, &[u8])> = parts.iter().map(|(name, text)| (name.as_str(), text.as_bytes())).collect();
    zip(&files)
}

/// The bytes of an `.xlsx` file holding several sheets, in the order they are tabbed.
pub fn book(sheets: &[Sheet<'_>]) -> Result<Vec<u8>, String> {
    let parts = parts(sheets)?;
    let files: Vec<(&str, &[u8])> = parts.iter().map(|(name, text)| (name.as_str(), text.as_bytes())).collect();
    zip(&files)
}

/// Every part of the workbook, as `(name inside the zip, XML)`. Writing the file is a zip of these;
/// the tests read them directly, so what is checked is the file a spreadsheet is handed.
///
/// The column widths are worked out from the longest cell in each column, with a little room, and
/// the header row is frozen. Neither is required by the format; both are what a person expects of
/// a table they are about to copy into an order form.
pub fn parts(sheets: &[Sheet<'_>]) -> Result<Vec<(String, String)>, String> {
    if sheets.is_empty() {
        return Err("a workbook with no sheets has nothing in it".to_string());
    }
    let mut overrides = String::new();
    let mut tabs = String::new();
    let mut rels = String::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    for (at, sheet) in sheets.iter().enumerate() {
        let n = at + 1;
        let body = sheet_xml(sheet);
        parts.push((format!("xl/worksheets/sheet{n}.xml"), body));
        overrides.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        tabs.push_str(&format!("<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", xml(sheet.name)));
        rels.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }
    let styles_at = sheets.len() + 1;
    rels.push_str(&format!(
        "<Relationship Id=\"rId{styles_at}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
    ));
    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
{overrides}</Types>"
    );
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets>{tabs}</sheets></workbook>"
    );
    let workbook_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    );
    let mut all: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types),
        ("_rels/.rels".to_string(), ROOT_RELS.to_string()),
        ("xl/workbook.xml".to_string(), workbook),
        ("xl/_rels/workbook.xml.rels".to_string(), workbook_rels),
        ("xl/styles.xml".to_string(), STYLES.to_string()),
    ];
    all.append(&mut parts);
    Ok(all)
}

/// One sheet's XML: its column widths, its header row when it has one, then its rows.
///
/// The header is a row above the data, in a bold face and held on screen while the rest scrolls.
/// A caller whose own first row already is the header gives `header: &[]` and hands every row over
/// in `rows`; then there is nothing above the data and nothing to freeze.
fn sheet_xml(sheet: &Sheet<'_>) -> String {
    let columns = sheet.header.len().max(sheet.widths.len()).max(sheet.rows.iter().map(Vec::len).max().unwrap_or(0));
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            if let Some(given) = sheet.widths.get(column) {
                return usize::try_from(*given).unwrap_or(0);
            }
            sheet
                .header
                .get(column)
                .map(|h| h.chars().count())
                .into_iter()
                .chain(sheet.rows.iter().filter_map(|row| row.get(column).map(cell_width)))
                .max()
                .unwrap_or(0)
        })
        .collect();
    // A spreadsheet counts a column's width in characters and a bit; ask for a little room.
    let mut cols = String::new();
    for (at, width) in widths.iter().enumerate() {
        let column = at + 1;
        let count = width.saturating_add(2).min(120);
        cols.push_str(&format!("<col min=\"{column}\" max=\"{column}\" width=\"{count}\" customWidth=\"1\"/>"));
    }
    let cols = if cols.is_empty() { cols } else { format!("<cols>{cols}</cols>") };
    let mut rows = String::new();
    if !sheet.header.is_empty() {
        rows.push_str("<row r=\"1\">");
        for (at, heading) in sheet.header.iter().enumerate() {
            rows.push_str(&cell(at + 1, 1, Cell::Text(heading), true));
        }
        rows.push_str("</row>");
    }
    for (at, row) in sheet.rows.iter().enumerate() {
        let line = at + 1 + usize::from(!sheet.header.is_empty());
        rows.push_str(&format!("<row r=\"{line}\">"));
        for (column, value) in row.iter().enumerate() {
            rows.push_str(&cell(column + 1, line, *value, false));
        }
        rows.push_str("</row>");
    }
    // With no header row there is nothing to hold on screen, and the view is the spreadsheet's.
    let views = if cols.is_empty() || sheet.header.is_empty() {
        String::new()
    } else {
        "<sheetViews><sheetView workbookViewId=\"0\">\
<pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>\
</sheetView></sheetViews>"
            .to_string()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
{views}{cols}<sheetData>{rows}</sheetData></worksheet>"
    )
}

/// How wide a cell asks its column to be.
fn cell_width(cell: &Cell<'_>) -> usize {
    match cell {
        Cell::Text(text) => text.chars().count(),
        Cell::Number(number) => format!("{number}").chars().count(),
        Cell::Blank => 0,
    }
}

/// One cell, at its address (`B3`), which a spreadsheet reads in place of counting.
fn cell(column: usize, row: usize, value: Cell<'_>, header: bool) -> String {
    let address = format!("{}{row}", column_name(column));
    let style = if header { " s=\"1\"" } else { "" };
    match value {
        Cell::Blank => format!("<c r=\"{address}\"{style}/>"),
        Cell::Number(number) => format!("<c r=\"{address}\"{style}><v>{}</v></c>", number_text(number)),
        Cell::Text(text) => format!("<c r=\"{address}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml(text)),
    }
}

/// A number as a spreadsheet writes one: a whole number without a decimal point, so `20` is 20
/// and not 20.0, and everything else with the one decimal an order reads.
fn number_text(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        return format!("{}", number as i64);
    }
    let mut text = format!("{number:.1}");
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    text
}

/// `A`, `Z`, `AA`: a column's name, as a spreadsheet writes an address.
fn column_name(column: usize) -> String {
    let mut left = column;
    let mut name = String::new();
    while left > 0 {
        let digit = (left - 1) % 26;
        name.insert(0, char::from(b'A' + u8::try_from(digit).unwrap_or(0)));
        left = (left - 1) / 26;
    }
    name
}

/// Text as XML: the characters that would otherwise end a tag or an entity, and nothing else. A
/// tab or a newline inside a cell is kept; a spreadsheet shows it.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>";

/// One bold font, for the header row, and nothing else: a DNA order has no use for more.
const STYLES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
<font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
<fill><patternFill patternType=\"gray125\"/></fill></fills>\
<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>\
<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
</styleSheet>";

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a sheet part back the way a spreadsheet does: each cell's address, whether it is text
    /// or a number, and what it holds. Deliberately a second reader of the same XML, so a mistake
    /// in what this file writes has to be made twice to pass.
    fn read(xml: &str) -> Vec<Vec<(String, String)>> {
        xml.split("<row ")
            .skip(1)
            .map(|row| {
                row.split("<c ")
                    .skip(1)
                    .map(|c| {
                        let address = c.split('"').nth(1).unwrap_or("").to_string();
                        let value = if let Some(rest) = c.split("<v>").nth(1) {
                            rest.split("</v>").next().unwrap_or("").to_string()
                        } else {
                            let inner = c.split("<t xml:space=\"preserve\">").nth(1).unwrap_or("");
                            unxml(inner.split("</t>").next().unwrap_or(""))
                        };
                        (address, value)
                    })
                    .collect()
            })
            .collect()
    }

    fn unxml(text: &str) -> String {
        text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
    }

    fn sheet_part(sheets: &[Sheet<'_>], which: usize) -> String {
        parts(sheets)
            .unwrap_or_default()
            .into_iter()
            .find(|(name, _)| *name == format!("xl/worksheets/sheet{}.xml", which + 1))
            .map(|(_, text)| text)
            .unwrap_or_default()
    }

    #[test]
    fn a_table_reads_back_its_header_and_every_row() {
        let rows = vec![
            vec![Cell::Text("pUC19 F"), Cell::Text("ACGTACGTACGTACGT"), Cell::Number(16.0), Cell::Number(48.7), Cell::Number(25.0)],
            vec![Cell::Text("pUC19 R"), Cell::Text("GGGGCCCCAAAATTTT"), Cell::Number(16.0), Cell::Number(55.2), Cell::Number(25.0)],
        ];
        let sheet = Sheet { name: "Order", header: &["name", "sequence", "length", "tm", "scale"], rows: &rows, widths: &[] };
        let read_back = read(&sheet_part(&[sheet], 0));
        assert_eq!(read_back.len(), 3);
        assert_eq!(read_back[0].iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["name", "sequence", "length", "tm", "scale"]);
        assert_eq!(read_back[1].iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["pUC19 F", "ACGTACGTACGTACGT", "16", "48.7", "25"]);
        assert_eq!(read_back[2][1].1, "GGGGCCCCAAAATTTT");
        // Every cell says where it is, so a spreadsheet never has to count.
        assert_eq!(read_back[1][0].0, "A2");
        assert_eq!(read_back[2][4].0, "E3");
    }

    /// Text is text: a name that looks like a number, and a name holding the characters that would
    /// otherwise end a tag, both come back exactly as they went in, and a number comes back as one.
    #[test]
    fn a_name_is_kept_as_text_whatever_it_holds() {
        let rows = vec![vec![Cell::Text("001 & <the> \"pair\""), Cell::Blank, Cell::Number(12.0)]];
        let sheet = Sheet { name: "Order", header: &["name", "tail", "length"], rows: &rows, widths: &[] };
        let xml = sheet_part(&[sheet], 0);
        let read_back = read(&xml);
        assert_eq!(read_back[1][0].1, "001 & <the> \"pair\"");
        assert_eq!(read_back[1][1].1, "");
        assert_eq!(read_back[1][2].1, "12");
        assert!(xml.contains("t=\"inlineStr\""), "a name is text, never a number or a formula");
        assert!(xml.contains("state=\"frozen\""), "the header row stays on screen");
    }

    /// A caller whose own first row is the header hands over every row and no separate header:
    /// nothing is written twice, and there is nothing to freeze.
    #[test]
    fn a_sheet_with_no_header_of_its_own_keeps_its_first_row_where_it_is() {
        let rows = vec![vec![Cell::Text("#"), Cell::Text("name")], vec![Cell::Number(1.0), Cell::Text("EGFP")]];
        let sheet = Sheet { name: "To order", header: &[], rows: &rows, widths: &[5, 24] };
        let xml = sheet_part(&[sheet], 0);
        let read_back = read(&xml);
        assert_eq!(read_back.len(), 2, "two rows, not three");
        assert_eq!(read_back[0][0].1, "#");
        assert_eq!(read_back[1][1].1, "EGFP");
        assert_eq!(read_back[1][0].1, "1");
        assert!(!xml.contains("state=\"frozen\""), "there is no header row to hold on screen");
    }

    /// The whole file, not only the sheet: the zip a spreadsheet opens, with the styles the header
    /// row needs and a relationship for every sheet.
    #[test]
    fn the_workbook_holds_every_part_a_spreadsheet_needs() {
        let rows = vec![vec![Cell::Text("a"), Cell::Text("ACGT"), Cell::Number(4.0)]];
        let sheets = [
            Sheet { name: "Order", header: &["name", "sequence", "length"], rows: &rows, widths: &[12] },
            Sheet { name: "Second", header: &["name"], rows: &rows, widths: &[] },
        ];
        let bytes = book(&sheets).unwrap_or_default();
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
        ] {
            assert!(bytes.windows(part.len()).any(|w| w == part.as_bytes()), "{part} is missing from the workbook");
        }
        let all = parts(&sheets).unwrap_or_default();
        let workbook = all.iter().find(|(name, _)| name == "xl/workbook.xml").map(|(_, text)| text.clone()).unwrap_or_default();
        assert!(workbook.contains("<sheet name=\"Order\" sheetId=\"1\" r:id=\"rId1\"/>"), "{workbook}");
        assert!(workbook.contains("sheetId=\"2\" r:id=\"rId2\""), "{workbook}");
        let rels = all.iter().find(|(name, _)| name == "xl/_rels/workbook.xml.rels").map(|(_, text)| text.clone()).unwrap_or_default();
        assert!(rels.contains("Target=\"styles.xml\""), "{rels}");
    }
}
