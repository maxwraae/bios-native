//! Restriction enzymes that come from plugin files.
//!
//! A plugin's enzyme file is data, in one of three shapes (see the contract page):
//! a JSON array of objects, a TSV with a `name,site,top_cut,bottom_cut` header row, or a
//! REBASE-style text block. Parsing is pure; [`install_plugin_enzymes`] then makes the entries
//! part of what [`crate::enzymes::enzymes`], [`crate::enzymes::get_enzyme`] and
//! [`crate::enzymes::find_cut_sites`] see, once per process.
//!
//! Offsets are plus-strand gap coordinates from the leftmost base of the recognition match, in
//! the same model as [`crate::enzymes`]. An entry with no offsets is recognition-only: it is
//! recorded as [`Cleavage::Unverified`] and never becomes a blunt cut.

use std::collections::HashMap;

use serde_json::Value;

use crate::enzymes::{Cleavage, Enzyme, install_plugin_enzymes};

/// Longest recognition site a plugin entry may have, the same bound the built-in table is held to.
pub const MAX_SITE_LENGTH: usize = 64;
/// Largest offset magnitude accepted, in bases from the start of the recognition match.
const MAX_OFFSET: i64 = 1000;

/// One enzyme as a plugin file states it, before it is given `'static` fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnzymeSpec {
    pub name: String,
    pub aliases: Vec<String>,
    /// Recognition sequence, uppercase IUPAC letters.
    pub site: String,
    /// Plus-strand top-strand gap offset, or `None` for a recognition-only entry.
    pub top_cut: Option<i64>,
    /// Plus-strand bottom-strand gap offset, or `None` for a recognition-only entry.
    pub bottom_cut: Option<i64>,
    /// Given by the file; when absent, inferred from the offsets lying outside the site.
    pub type2s: Option<bool>,
}

impl EnzymeSpec {
    /// Whether this entry cuts outside its recognition site. An explicit `type2s` wins; otherwise
    /// a cut beyond either end of the site makes it a Type IIS cutter.
    pub fn is_type2s(&self) -> bool {
        if let Some(given) = self.type2s {
            return given;
        }
        let len = self.site.len() as i64;
        self.top_cut.is_some_and(|t| t > len || t < 0) || self.bottom_cut.is_some_and(|b| b > len || b < 0)
    }
}

/// Parse an enzyme file, choosing the shape from its text: a JSON array, a header-led TSV (or
/// comma-separated file with the same header), or REBASE-style lines. Every entry is validated;
/// one bad entry fails the whole file, so a plugin's enzyme file is either wholly loaded or
/// skipped and reported.
pub fn parse_enzyme_file(text: &str) -> Result<Vec<EnzymeSpec>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return Err("the file is empty".into());
    }
    let specs = if trimmed.starts_with('[') {
        parse_json(trimmed)?
    } else if first_content_line(trimmed).is_some_and(looks_like_header) {
        parse_tsv(trimmed)?
    } else {
        parse_rebase(trimmed)?
    };
    if specs.is_empty() {
        return Err("the file holds no enzymes".into());
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, spec) in specs.iter().enumerate() {
        if let Some(first) = seen.insert(spec.name.to_uppercase(), i) {
            return Err(format!("{} appears more than once (entries {} and {})", spec.name, first + 1, i + 1));
        }
    }
    Ok(specs)
}

fn first_content_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//"))
}

fn looks_like_header(line: &str) -> bool {
    let delimiter = if line.contains('\t') { '\t' } else { ',' };
    let fields: Vec<String> = line.split(delimiter).map(|f| f.trim().trim_matches('"').to_ascii_lowercase()).collect();
    fields.iter().any(|f| f == "name")
        && fields.iter().any(|f| f == "site")
        && fields.len() >= 2
        && fields.iter().all(|f| !f.contains(char::is_whitespace))
}

// --- JSON array ---

fn parse_json(text: &str) -> Result<Vec<EnzymeSpec>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("is not valid JSON ({e})"))?;
    let Some(items) = value.as_array() else {
        return Err("the JSON is not an array of enzymes".into());
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let n = i + 1;
        let Some(obj) = item.as_object() else {
            return Err(format!("entry {n} is not a JSON object"));
        };
        let name = text_field(obj.get("name"), "name", n)?;
        let site = text_field(obj.get("site"), "site", n)?;
        let aliases = match obj.get("aliases") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(list)) => list
                .iter()
                .enumerate()
                .map(|(k, a)| a.as_str().map(|s| s.trim().to_string()).ok_or_else(|| format!("entry {n} ({name}): alias {} is not a string", k + 1)))
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(format!("entry {n} ({name}): aliases is not a list of names")),
        };
        let top_cut = offset_field(obj.get("top_cut"), "top_cut", n, &name)?;
        let bottom_cut = offset_field(obj.get("bottom_cut"), "bottom_cut", n, &name)?;
        let type2s = match obj.get("type2s") {
            None | Some(Value::Null) => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => return Err(format!("entry {n} ({name}): type2s is not true or false")),
        };
        out.push(validated(EnzymeSpec { name, aliases, site, top_cut, bottom_cut, type2s }, &format!("entry {n}"))?);
    }
    Ok(out)
}

fn text_field(value: Option<&Value>, field: &str, n: usize) -> Result<String, String> {
    match value {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_string()),
        Some(Value::String(_)) => Err(format!("entry {n}: {field} is empty")),
        Some(_) => Err(format!("entry {n}: {field} is not a string")),
        None => Err(format!("entry {n}: {field} is missing")),
    }
}

fn offset_field(value: Option<&Value>, field: &str, n: usize, name: &str) -> Result<Option<i64>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| format!("entry {n} ({name}): {field} is not a whole number")),
    }
}

// --- TSV / comma-separated with header ---

fn parse_tsv(text: &str) -> Result<Vec<EnzymeSpec>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((header_at, header_line)) = lines.iter().enumerate().find(|(_, l)| !l.trim().is_empty() && !l.trim().starts_with('#')) else {
        return Err("the file is empty".into());
    };
    let delimiter = if header_line.contains('\t') { '\t' } else { ',' };
    let columns: Vec<String> = header_line.split(delimiter).map(|f| f.trim().trim_matches('"').to_ascii_lowercase()).collect();
    let column = |name: &str| columns.iter().position(|c| c == name);
    let (Some(name_col), Some(site_col)) = (column("name"), column("site")) else {
        return Err("the header needs a name and a site column".into());
    };
    let top_col = column("top_cut");
    let bottom_col = column("bottom_cut");
    let aliases_col = column("aliases");
    let type2s_col = column("type2s");
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(header_at + 1) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let n = i + 1;
        let fields: Vec<&str> = line.split(delimiter).map(|f| f.trim().trim_matches('"')).collect();
        let at = |col: Option<usize>| col.and_then(|c| fields.get(c)).copied().unwrap_or("").trim();
        let name = at(Some(name_col));
        if name.is_empty() {
            return Err(format!("line {n}: name is empty"));
        }
        let site = at(Some(site_col));
        let parse_offset = |text: &str, field: &str| -> Result<Option<i64>, String> {
            if text.is_empty() {
                return Ok(None);
            }
            text.parse::<i64>().map(Some).map_err(|_| format!("line {n} ({name}): {field} is not a whole number"))
        };
        let top_cut = parse_offset(at(top_col), "top_cut")?;
        let bottom_cut = parse_offset(at(bottom_col), "bottom_cut")?;
        let aliases = at(aliases_col).split([';', '|']).map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).collect();
        let type2s = match at(type2s_col).to_ascii_lowercase().as_str() {
            "" => None,
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            other => return Err(format!("line {n} ({name}): type2s is \"{other}\", not true or false")),
        };
        out.push(validated(
            EnzymeSpec { name: name.to_string(), aliases, site: site.to_string(), top_cut, bottom_cut, type2s },
            &format!("line {n}"),
        )?);
    }
    Ok(out)
}

// --- REBASE-style text ---

fn parse_rebase(text: &str) -> Result<Vec<EnzymeSpec>, String> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            return Err(format!("line {n}: expected `Name <site> ...`"));
        }
        let name = tokens[0].to_string();
        let mut rest: Vec<&str> = tokens[2..].to_vec();
        let joined;
        let (site_token, caret_offset): (&str, Option<i64>) = if rest.first() == Some(&"^") {
            // `Name <site> ^ <offset> [blunt]`
            let Some(offset) = rest.get(1) else {
                return Err(format!("line {n} ({name}): `^` needs an offset after it"));
            };
            let offset = offset.parse::<i64>().map_err(|_| format!("line {n} ({name}): offset \"{offset}\" is not a whole number"))?;
            rest = rest[2..].to_vec();
            (tokens[1], Some(offset))
        } else if let Some((left, right)) = tokens[1].split_once('^') {
            // `Name G^AATTC [blunt]`: the caret sits in the site itself.
            let offset = i64::try_from(left.len()).map_err(|_| format!("line {n} ({name}): site is too long"))?;
            joined = format!("{left}{right}");
            (&joined, Some(offset))
        } else {
            (tokens[1], None)
        };
        let site_upper = site_token.to_ascii_uppercase();
        let (top_cut, bottom_cut) = if let Some(offset) = caret_offset {
            let blunt = rest.iter().any(|t| t.eq_ignore_ascii_case("blunt"));
            if blunt {
                (Some(offset), Some(offset))
            } else if palindromic(&site_upper) {
                (Some(offset), Some(i64::try_from(site_upper.len()).unwrap_or(0) - offset))
            } else {
                return Err(format!(
                    "line {n} ({name}): a caret cut on a non-palindromic site needs both offsets; write `{name} {site_token} cut: top bottom`"
                ));
            }
        } else if rest.is_empty() {
            // Just `Name <site>`: recognition only.
            (None, None)
        } else if rest[0].eq_ignore_ascii_case("blunt") {
            if rest.len() > 1 {
                return Err(format!("line {n} ({name}): unexpected text after `blunt`"));
            }
            let len = i64::try_from(site_upper.len()).unwrap_or(0);
            if len % 2 != 0 {
                return Err(format!("line {n} ({name}): a blunt cut is at the middle of the site, so the site must have an even length"));
            }
            (Some(len / 2), Some(len / 2))
        } else if rest[0].eq_ignore_ascii_case("cut:") {
            let (Some(top), Some(bottom)) = (rest.get(1), rest.get(2)) else {
                return Err(format!("line {n} ({name}): cut: needs two offsets, top then bottom"));
            };
            if rest.len() > 3 {
                return Err(format!("line {n} ({name}): unexpected text after the two offsets"));
            }
            let top = top.parse::<i64>().map_err(|_| format!("line {n} ({name}): top offset \"{top}\" is not a whole number"))?;
            let bottom = bottom.parse::<i64>().map_err(|_| format!("line {n} ({name}): bottom offset \"{bottom}\" is not a whole number"))?;
            (Some(top), Some(bottom))
        } else {
            return Err(format!("line {n} ({name}): expected `cut: top bottom`, `blunt` or `^ offset` after the site"));
        };
        out.push(validated(EnzymeSpec { name, aliases: Vec::new(), site: site_upper, top_cut, bottom_cut, type2s: None }, &format!("line {n}"))?);
    }
    Ok(out)
}

// --- Validation and conversion ---

fn validated(mut spec: EnzymeSpec, at: &str) -> Result<EnzymeSpec, String> {
    spec.name = spec.name.trim().to_string();
    spec.site = spec.site.trim().to_ascii_uppercase();
    spec.aliases = spec.aliases.into_iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    valid_name(&spec.name).map_err(|why| format!("{at}: enzyme name {:?} {why}", spec.name))?;
    for alias in &spec.aliases {
        valid_name(alias).map_err(|why| format!("{at} ({}): alias {alias:?} {why}", spec.name))?;
    }
    if spec.site.is_empty() {
        return Err(format!("{at} ({}): site is empty", spec.name));
    }
    if spec.site.len() > MAX_SITE_LENGTH {
        return Err(format!("{at} ({}): site is longer than {MAX_SITE_LENGTH} bases", spec.name));
    }
    if let Some(bad) = spec.site.chars().find(|c| iupac_bases(*c).is_none()) {
        return Err(format!("{at} ({}): site \"{}\" has {bad:?}, which is not an IUPAC base letter", spec.name, spec.site));
    }
    if spec.top_cut.is_some() != spec.bottom_cut.is_some() {
        return Err(format!("{at} ({}): give both top_cut and bottom_cut, or neither for a recognition-only entry", spec.name));
    }
    for offset in [spec.top_cut, spec.bottom_cut].into_iter().flatten() {
        if offset.abs() > MAX_OFFSET {
            return Err(format!("{at} ({}): offset {offset} is beyond ±{MAX_OFFSET}", spec.name));
        }
    }
    Ok(spec)
}

fn valid_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("is empty");
    }
    if name.len() > 64 {
        return Err("is longer than 64 characters");
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+' | '(' | ')' | '/')) {
        return Err("has characters an enzyme name does not have");
    }
    Ok(())
}

/// The bases an IUPAC letter stands for, as a bit mask over A, C, G, T.
fn iupac_bases(c: char) -> Option<u8> {
    Some(match c.to_ascii_uppercase() {
        'A' => 0b0001,
        'C' => 0b0010,
        'G' => 0b0100,
        'T' => 0b1000,
        'R' => 0b0101,
        'Y' => 0b1010,
        'S' => 0b0110,
        'W' => 0b1001,
        'K' => 0b1100,
        'M' => 0b0011,
        'B' => 0b1110,
        'D' => 0b1101,
        'H' => 0b1011,
        'V' => 0b0111,
        'N' => 0b1111,
        _ => return None,
    })
}

/// Every IUPAC ambiguity code, in the same set the built-in table's patterns use: a site letter
/// matches a sequence letter when the sequence's bases are a subset of the site letter's bases.
/// This is why `N` matches an ambiguous base such as `R`, as the table's own patterns do.
const IUPAC_CODES: &str = "abcdghkmnrstvwy";

fn expansion(c: char) -> Option<String> {
    let code = iupac_bases(c)?;
    Some(IUPAC_CODES.chars().filter(|x| iupac_bases(*x).is_some_and(|bases| bases & !code == 0)).collect())
}

/// The IUPAC complement of one letter.
fn complement(c: char) -> Option<char> {
    Some(match c.to_ascii_uppercase() {
        'A' => 'T',
        'C' => 'G',
        'G' => 'C',
        'T' => 'A',
        'R' => 'Y',
        'Y' => 'R',
        'S' => 'S',
        'W' => 'W',
        'K' => 'M',
        'M' => 'K',
        'B' => 'V',
        'V' => 'B',
        'D' => 'H',
        'H' => 'D',
        'N' => 'N',
        _ => return None,
    })
}

/// Reverse complement of an IUPAC site.
pub fn revcomp_iupac(site: &str) -> String {
    site.chars().rev().filter_map(complement).collect()
}

fn palindromic(site: &str) -> bool {
    revcomp_iupac(site) == site.to_ascii_uppercase()
}

/// The pattern `compile_site` reads, in the same shape as the built-in table's `forward_regex`
/// (`g{2}tctc`, `[agr]a{2}t{2}[cty]`).
pub fn site_pattern(site: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = site.chars().peekable();
    while let Some(c) = chars.next() {
        let letters = expansion(c).ok_or_else(|| format!("{c:?} is not an IUPAC base letter"))?;
        let mut count = 1usize;
        while chars.peek().is_some_and(|next| expansion(*next).as_deref() == Some(letters.as_str())) {
            chars.next();
            count += 1;
        }
        if letters.len() == 1 {
            out.push_str(&letters);
        } else {
            out.push('[');
            out.push_str(&letters);
            out.push(']');
        }
        if count > 1 {
            out.push('{');
            out.push_str(&count.to_string());
            out.push('}');
        }
    }
    Ok(out)
}

/// Give a spec its `'static` fields, as the enzyme table has them. Leaks a fixed, small number of
/// bytes per plugin enzyme (once per process; called only from the startup loader).
pub fn build_enzyme(spec: &EnzymeSpec, source: &str) -> Result<Enzyme, String> {
    let site_upper = spec.site.to_ascii_uppercase();
    if site_upper.is_empty() || site_upper.len() > MAX_SITE_LENGTH || site_upper.chars().any(|c| iupac_bases(c).is_none()) {
        return Err(format!("{}: site {:?} is not valid", spec.name, spec.site));
    }
    let forward = site_pattern(&site_upper)?;
    let reverse_site = revcomp_iupac(&site_upper);
    let reverse = site_pattern(&reverse_site)?;
    let leaked = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let name = leaked(spec.name.clone());
    let aliases: Vec<&'static str> = spec.aliases.iter().map(|a| leaked(a.clone())).collect();
    let aliases: &'static [&'static str] = Box::leak(aliases.into_boxed_slice());
    let site = leaked(site_upper.clone());
    let forward_regex = leaked(forward);
    let reverse_regex = leaked(reverse);
    let cleavage = match (spec.top_cut, spec.bottom_cut) {
        (Some(top), Some(bottom)) => Cleavage::Supported { top_snip_offset: top, bottom_snip_offset: bottom, additional_cuts: &[] },
        _ => Cleavage::Unverified,
    };
    let cleavage_source = Some(leaked(format!("plugin: {source}")));
    Ok(Enzyme {
        name,
        aliases,
        site,
        forward_regex,
        reverse_regex,
        length: site_upper.len(),
        palindromic: reverse_site == site_upper,
        type2s: spec.is_type2s(),
        cleavage,
        cleavage_source,
    })
}

/// Build plugin enzymes from specs and add them to the tables the enzyme lookups read. When an
/// enzyme has the same name as a built-in entry it replaces that entry. Returns how many entries
/// were added.
pub fn install_enzyme_specs(specs: &[EnzymeSpec], source: &str) -> Result<usize, String> {
    let mut built = Vec::with_capacity(specs.len());
    for spec in specs {
        built.push(build_enzyme(spec, source)?);
    }
    let count = built.len();
    install_plugin_enzymes(built);
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iupac_sites_become_the_tables_own_patterns() {
        assert_eq!(site_pattern("GGTCTC").unwrap(), "g{2}tctc");
        assert_eq!(site_pattern("RAATTY").unwrap(), "[agr]a{2}t{2}[cty]");
        assert_eq!(site_pattern("GACNNNNNNGTC").unwrap(), "gac[abcdghkmnrstvwy]{6}gtc");
    }

    #[test]
    fn complement_round_trips() {
        assert_eq!(revcomp_iupac("GGTCTC"), "GAGACC");
        assert_eq!(revcomp_iupac("RAATTY"), "RAATTY");
    }
}
