//! The cleanup journal. Only fixed events and values of a fixed shape can be
//! written to it, so it cannot hold a device identity.

use std::fmt;

pub const HEADER: &str = "dssa-journal 1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Sign,
    Trust,
    Package,
    RemoveNodes,
    RemovePackage,
    RemoveCerts,
}

impl Step {
    const ALL: [Step; 6] = [
        Step::Sign,
        Step::Trust,
        Step::Package,
        Step::RemoveNodes,
        Step::RemovePackage,
        Step::RemoveCerts,
    ];

    fn name(self) -> &'static str {
        match self {
            Step::Sign => "sign",
            Step::Trust => "trust",
            Step::Package => "package",
            Step::RemoveNodes => "remove-nodes",
            Step::RemovePackage => "remove-package",
            Step::RemoveCerts => "remove-certs",
        }
    }

    fn parse(text: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|step| step.name() == text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Intent(Step),
    Done(Step),
    Failed(Step),
    Thumbprint(String),
    Published(String),
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entry::Intent(step) => write!(f, "intent {}", step.name()),
            Entry::Done(step) => write!(f, "done {}", step.name()),
            Entry::Failed(step) => write!(f, "failed {}", step.name()),
            Entry::Thumbprint(value) => write!(f, "thumbprint {value}"),
            Entry::Published(value) => write!(f, "published {value}"),
        }
    }
}

pub fn is_thumbprint(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `oemNN.inf`, the only kind of name Windows gives a published package.
pub fn is_published_name(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower
        .strip_prefix("oem")
        .and_then(|rest| rest.strip_suffix(".inf"))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn parse_line(line: &str) -> Option<Entry> {
    let (kind, value) = line.split_once(' ')?;
    match kind {
        "intent" => Step::parse(value).map(Entry::Intent),
        "done" => Step::parse(value).map(Entry::Done),
        "failed" => Step::parse(value).map(Entry::Failed),
        "thumbprint" if is_thumbprint(value) => Some(Entry::Thumbprint(value.to_owned())),
        "published" if is_published_name(value) => Some(Entry::Published(value.to_owned())),
        _ => None,
    }
}

/// None for another format or a damaged file, except that a last line cut short
/// by a crash is dropped. Cleanup reads Windows itself and does not need this.
pub fn parse(text: &str) -> Option<Vec<Entry>> {
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let lines: Vec<&str> = lines.collect();
    let complete = text.ends_with('\n');
    let mut entries = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        match parse_line(line) {
            Some(entry) => entries.push(entry),
            None if !complete && index + 1 == lines.len() => {}
            None => return None,
        }
    }
    Some(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THUMB: &str = "0123456789ABCDEF0123456789ABCDEF01234567";

    #[test]
    fn every_entry_reads_back() {
        let entries = vec![
            Entry::Intent(Step::Sign),
            Entry::Thumbprint(THUMB.into()),
            Entry::Done(Step::Trust),
            Entry::Failed(Step::RemovePackage),
            Entry::Published("oem12.inf".into()),
            Entry::Done(Step::RemoveCerts),
            Entry::Intent(Step::RemoveNodes),
            Entry::Intent(Step::Package),
        ];
        let mut text = format!("{HEADER}\n");
        for entry in &entries {
            text.push_str(&format!("{entry}\n"));
        }
        assert_eq!(parse(&text), Some(entries));
    }

    #[test]
    fn other_formats_and_damage_are_refused() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("dssa-journal 2\n"), None);
        assert_eq!(parse(&format!("{HEADER}\nsomething else\n")), None);
    }

    #[test]
    fn a_device_identity_has_no_way_in() {
        for line in [
            "thumbprint USB\\VID_05AC&PID_1905\\00008132-0000000000001111",
            "published ECID:0000000000001111",
            "published oem.inf",
            "intent ECID:0000000000001111",
        ] {
            assert_eq!(parse(&format!("{HEADER}\n{line}\n")), None, "{line}");
        }
    }

    #[test]
    fn a_line_cut_short_by_a_crash_is_dropped() {
        assert_eq!(
            parse(&format!("{HEADER}\nintent sign\nthumbpr")),
            Some(vec![Entry::Intent(Step::Sign)])
        );
    }
}
