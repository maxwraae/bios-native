//! The table that says what to make: one line per child.
//!
//! Three things are orthogonal and stay that way. A PARENT is a file that knows nothing about any
//! job. An INSERT is a file with no arms, no sites and no position. WHERE is a column — which is
//! what lets the same parent appear on two lines at different places, or twice on one line for
//! two changes in one child, and what lets one insert go into a thousand different parents.
//!
//! The reader is deliberately not `build::parse_insert_text`. That one splits on tab, comma AND
//! semicolon at once, handles no quoting, and drops any row with no base-like cell on purpose —
//! all right for pasted sequence, all wrong for a file that decides what you buy. **A row that
//! will not read is an error naming its line, never a row that quietly vanishes.**

use crate::plan::Where;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for RowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for RowError {}

fn bad<T>(line: usize, message: impl Into<String>) -> Result<T, RowError> {
    Err(RowError { line, message: message.into() })
}

/// One line of the table, with the line it came from so that anything wrong can name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Row>,
}

impl Table {
    /// The index of a named column, matched without regard to case or surrounding space.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|h| h.eq_ignore_ascii_case(name))
    }

    pub fn cell<'r>(&self, row: &'r Row, name: &str) -> Option<&'r str> {
        let i = self.column(name)?;
        row.cells.get(i).map(String::as_str).filter(|s| !s.is_empty())
    }
}

/// Read a comma- or tab-separated table.
///
/// The delimiter is decided once, from the header line, rather than per line: a file whose first
/// line is comma-separated is a comma-separated file, and a later line that happens to hold a tab
/// is a cell with a tab in it.
pub fn read_table(text: &str) -> Result<Table, RowError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = text.split('\n').enumerate().filter(|(_, l)| !skip(l));

    let Some((n, header)) = lines.next() else { return Ok(Table::default()) };
    let delimiter = if header.contains('\t') && !header.contains(',') { '\t' } else { ',' };
    let headers = split_row(header, delimiter, n + 1)?;
    if headers.iter().all(String::is_empty) {
        return bad(n + 1, "the first line names the columns, and this one names none");
    }

    let mut rows = Vec::new();
    for (i, line) in lines {
        let line_no = i + 1;
        let cells = split_row(line, delimiter, line_no)?;
        if cells.len() > headers.len() {
            return bad(line_no, format!("{} cells, and the table has {} columns", cells.len(), headers.len()));
        }
        let mut cells = cells;
        cells.resize(headers.len(), String::new());
        rows.push(Row { line: line_no, cells });
    }
    Ok(Table { headers, rows })
}

/// Blank lines and comments are not rows. Everything else is, and must read.
fn skip(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

fn split_row(line: &str, delimiter: char, line_no: usize) -> Result<Vec<String>, RowError> {
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            c if c == delimiter && !quoted => out.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if quoted {
        return bad(line_no, "a quote is opened and never closed");
    }
    out.push(cell);
    Ok(out.into_iter().map(|c| c.trim().to_string()).collect())
}

// ── WHERE ────────────────────────────────────────────────────────────────────────────────────

/// What a WHERE cell meant, before it is resolved against any particular parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// `1200|1201` — between these two bases, nothing removed.
    Between(i64),
    /// `1200..1300` — this stretch leaves.
    Span(i64, i64),
    /// `feature:MCS` — the named feature leaves.
    Feature(String),
    /// `EcoRI..HindIII` — cut here.
    /// Two enzymes, and which of the two arcs they define leaves. `None` leaves it to the method.
    Enzymes(String, String, Option<crate::gibson::OpeningArc>),
    /// `whole` — nothing is cut out; the molecule is the template.
    Whole,
}

impl Place {
    /// True of the places that mean the same thing in every parent.
    ///
    /// This is the rule the transpose rests on: base 1200 is a DIFFERENT place in every plasmid,
    /// so a line naming many parents may not use a coordinate. A feature or an enzyme is found in
    /// each parent on its own terms, and a parent that has neither drops out with a reason.
    pub fn travels(&self) -> bool {
        matches!(self, Place::Feature(_) | Place::Enzymes(..) | Place::Whole)
    }

    /// The same place as the planner takes it, where no parent is needed to say so.
    pub fn fixed(&self) -> Option<Where> {
        match self {
            Place::Between(n) => Some(Where::After(*n)),
            Place::Span(a, b) => Some(Where::Span { from: *a, to: *b }),
            Place::Whole => Some(Where::Whole),
            Place::Enzymes(a, b, arc) => Some(Where::Enzymes { names: [a.clone(), b.clone()], arc: *arc, keep_sites: true }),
            Place::Feature(_) => None,
        }
    }
}

/// Read one WHERE cell.
pub fn read_place(cell: &str, line: usize) -> Result<Place, RowError> {
    let cell = cell.trim();
    if cell.eq_ignore_ascii_case("whole") {
        return Ok(Place::Whole);
    }
    if let Some(name) = cell.strip_prefix("feature:") {
        let name = name.trim();
        return if name.is_empty() { bad(line, "feature: needs a feature's name after it") } else { Ok(Place::Feature(name.to_string())) };
    }
    if let Some((a, b)) = cell.split_once('|') {
        let (a, b) = (number(a, line)?, number(b, line)?);
        return if b == a + 1 {
            Ok(Place::Between(a))
        } else {
            bad(line, format!("{a}|{b} is not two bases next to each other; a point between bases is written like {a}|{}", a + 1))
        };
    }
    if let Some((a, b)) = cell.split_once("..") {
        let (a, b) = (a.trim(), b.trim());
        return match (a.parse::<i64>(), b.parse::<i64>()) {
            (Ok(from), Ok(to)) => Ok(Place::Span(from, to)),
            // TWO CUTS ON A CIRCLE DEFINE TWO STRETCHES, and the pair says nothing about which
            // one you meant to take out. A cell may say, by naming it after the enzymes:
            // "EcoRI..HindIII origin" takes out the way round through the origin instead of the
            // stretch between the sites, which on most plasmids is the difference between
            // losing a polylinker and losing the marker. Unsaid, the method chooses.
            (Err(_), Err(_)) if !a.is_empty() && !b.is_empty() => {
                let (b, arc) = match b.rsplit_once(char::is_whitespace) {
                    Some((name, "origin")) => (name.trim(), Some(crate::gibson::OpeningArc::Origin)),
                    Some((name, "between")) => (name.trim(), Some(crate::gibson::OpeningArc::Between)),
                    _ => (b, None),
                };
                if b.is_empty() {
                    return bad(line, format!("{cell:?} names an arc but not a second enzyme"));
                }
                Ok(Place::Enzymes(a.to_string(), b.to_string(), arc))
            }
            _ => bad(line, format!("{cell:?} is neither two positions nor two enzymes")),
        };
    }
    bad(
        line,
        format!(
            "{cell:?} does not say where. Write 1200|1201 for a point, 1200..1300 for a stretch that leaves, feature:MCS for a named feature, EcoRI..HindIII to cut, or whole"
        ),
    )
}

fn number(text: &str, line: usize) -> Result<i64, RowError> {
    match text.trim().parse::<i64>() {
        Ok(n) => Ok(n),
        Err(_) => bad(line, format!("{:?} is not a position", text.trim())),
    }
}
