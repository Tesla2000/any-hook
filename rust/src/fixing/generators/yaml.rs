use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};
use fancy_regex::Regex;
use yaml_rust2::parser::{Event, Parser, Tag};
use yaml_rust2::scanner::TScalarStyle;

const MERGE: &str = "<<";
const INTEGER: &str = r"\A(?:[-+]?0b[0-1_]+|[-+]?0[0-7_]+|[-+]?(?:0|[1-9][0-9_]*)|[-+]?0x[0-9a-fA-F_]+|[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)\z";
const FLOAT: &str = r"\A(?:[-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+][0-9]+)?|\.[0-9][0-9_]*(?:[eE][-+][0-9]+)?|[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))\z";

const TIMESTAMP: &str = r"\A(?:[0-9]{4}-[0-9]{2}-[0-9]{2}|[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(?:[Tt]|[ \t]+)[0-9]{1,2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9]{1,2}(?::[0-9]{2})?))?)\z";
const TIMESTAMP_PARTS: &str = r"\A(?P<year>[0-9]{4})-(?P<month>[0-9]{1,2})-(?P<day>[0-9]{1,2})(?:(?:[Tt]|[ \t]+)(?P<hour>[0-9]{1,2}):(?P<minute>[0-9]{2}):(?P<second>[0-9]{2})(?:\.(?P<fraction>[0-9]*))?(?:[ \t]*(?P<tz>Z|(?P<sign>[-+])(?P<tz_hour>[0-9]{1,2})(?::(?P<tz_minute>[0-9]{2}))?))?)?\z";
const MAX_MICROSECOND_DIGITS: usize = 6;
const MINUTES_PER_DAY: i64 = 24 * 60;

#[derive(Clone)]
pub enum Node {
    Scalar(Option<String>),
    Sequence(Vec<Node>),
    Mapping(Vec<(String, Node)>),
}

pub fn upsert<V>(entries: &mut Vec<(String, V)>, key: String, value: V) {
    match entries.iter_mut().find(|(existing, _)| *existing == key) {
        Some(entry) => entry.1 = value,
        None => entries.push((key, value)),
    }
}

fn sexagesimal(digits: &str) -> f64 {
    digits.split(':').fold(0.0, |total, part| {
        total * 60.0 + part.parse::<f64>().unwrap_or_default()
    })
}

fn integer(text: &str) -> Option<String> {
    let cleaned = text.replace('_', "");
    let (sign, digits) = match cleaned.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", cleaned.strip_prefix('+').unwrap_or(&cleaned)),
    };
    let value = if let Some(binary) = digits.strip_prefix("0b") {
        i128::from_str_radix(binary, 2).ok()?
    } else if let Some(hexadecimal) = digits.strip_prefix("0x") {
        i128::from_str_radix(hexadecimal, 16).ok()?
    } else if digits.contains(':') {
        digits.split(':').try_fold(0_i128, |total, part| {
            Some(total * 60 + part.parse::<i128>().ok()?)
        })?
    } else if digits.len() > 1 && digits.starts_with('0') {
        i128::from_str_radix(digits, 8).ok()?
    } else {
        digits.parse().ok()?
    };
    let sign = if value == 0 { "" } else { sign };
    Some(format!("{sign}{value}"))
}

fn float(text: &str) -> Option<String> {
    let cleaned = text.replace('_', "").to_lowercase();
    let negative = cleaned.starts_with('-');
    let digits = cleaned.trim_start_matches(['-', '+']);
    let magnitude = match digits {
        ".inf" => f64::INFINITY,
        ".nan" => f64::NAN,
        value if value.contains(':') => sexagesimal(value),
        value => value.parse().ok()?,
    };
    let value = if negative { -magnitude } else { magnitude };
    Some(if value.is_nan() {
        "nan".to_owned()
    } else if value.is_infinite() {
        format!("{value}")
    } else {
        format!("{value:?}")
    })
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn timestamp(text: &str) -> Result<String> {
    let invalid = || anyhow!("invalid timestamp {text:?}");
    let parts = Regex::new(TIMESTAMP_PARTS)?
        .captures(text)?
        .ok_or_else(invalid)?;
    let number = |name: &str| -> i64 {
        parts
            .name(name)
            .and_then(|found| found.as_str().parse().ok())
            .unwrap_or_default()
    };
    let (year, month, day) = (number("year"), number("month"), number("day"));
    if year < 1 || !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return Err(invalid());
    }
    let date = format!("{year:04}-{month:02}-{day:02}");
    if parts.name("hour").is_none() {
        return Ok(date);
    }
    let (hour, minute, second) = (number("hour"), number("minute"), number("second"));
    if hour > 23 || minute > 59 || second > 59 {
        return Err(invalid());
    }
    let mut clock = format!("{hour:02}:{minute:02}:{second:02}");
    let fraction = parts.name("fraction").map_or("", |found| found.as_str());
    let microseconds: i64 = format!("{fraction:0<6}")[..MAX_MICROSECOND_DIGITS]
        .parse()
        .unwrap_or_default();
    if microseconds != 0 {
        clock.push_str(&format!(".{microseconds:06}"));
    }
    let offset = match (parts.name("sign"), parts.name("tz")) {
        (Some(sign), _) => {
            let minutes = number("tz_hour") * 60 + number("tz_minute");
            if minutes >= MINUTES_PER_DAY {
                return Err(invalid());
            }
            let sign = if sign.as_str() == "-" && minutes != 0 {
                '-'
            } else {
                '+'
            };
            format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
        }
        (None, Some(_)) => "+00:00".to_owned(),
        (None, None) => String::new(),
    };
    Ok(format!("{date} {clock}{offset}"))
}

fn plain(text: String) -> Result<Option<String>> {
    Ok(match text.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => None,
        "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON" => {
            Some("True".to_owned())
        }
        "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => {
            Some("False".to_owned())
        }
        other if Regex::new(INTEGER)?.is_match(other)? => integer(other).or(Some(text)),
        other if Regex::new(FLOAT)?.is_match(other)? => float(other).or(Some(text)),
        other if Regex::new(TIMESTAMP)?.is_match(other)? => Some(timestamp(other)?),
        _ => Some(text),
    })
}

fn scalar(text: String, style: TScalarStyle, tag: Option<&Tag>) -> Result<Node> {
    Ok(Node::Scalar(match (style, tag) {
        (TScalarStyle::Plain, None) => plain(text)?,
        _ => Some(text),
    }))
}

struct Loader<'a> {
    parser: Parser<std::str::Chars<'a>>,
    anchors: HashMap<usize, Node>,
}

impl Loader<'_> {
    fn next(&mut self) -> Result<Event> {
        Ok(self.parser.next_token()?.0)
    }

    fn node(&mut self, event: Event) -> Result<Node> {
        let (anchor, node) = match event {
            Event::Alias(anchor) => {
                return self
                    .anchors
                    .get(&anchor)
                    .cloned()
                    .ok_or_else(|| anyhow!("recursive YAML alias"));
            }
            Event::Scalar(text, style, anchor, tag) => (anchor, scalar(text, style, tag.as_ref())?),
            Event::SequenceStart(anchor, _) => (anchor, self.sequence()?),
            Event::MappingStart(anchor, _) => (anchor, self.mapping()?),
            other => bail!("unexpected YAML event {other:?}"),
        };
        if anchor > 0 {
            self.anchors.insert(anchor, node.clone());
        }
        Ok(node)
    }

    fn sequence(&mut self) -> Result<Node> {
        let mut items = Vec::new();
        loop {
            match self.next()? {
                Event::SequenceEnd => return Ok(Node::Sequence(items)),
                event => items.push(self.node(event)?),
            }
        }
    }

    fn mapping(&mut self) -> Result<Node> {
        let mut merged = Vec::new();
        let mut own = Vec::new();
        loop {
            let key = match self.next()? {
                Event::MappingEnd => break,
                event => event,
            };
            let merge =
                matches!(&key, Event::Scalar(text, TScalarStyle::Plain, _, None) if text == MERGE);
            let key = self.node(key)?;
            let value = self.next()?;
            let value = self.node(value)?;
            if merge {
                merge_into(&mut merged, value)?;
                continue;
            }
            let Node::Scalar(key) = key else {
                bail!("YAML mapping keys must be scalars");
            };
            own.push((key.unwrap_or_else(|| "None".to_owned()), value));
        }
        for (key, value) in own {
            upsert(&mut merged, key, value);
        }
        Ok(Node::Mapping(merged))
    }
}

fn merge_into(target: &mut Vec<(String, Node)>, source: Node) -> Result<()> {
    match source {
        Node::Mapping(entries) => {
            for (key, value) in entries {
                upsert(target, key, value);
            }
        }
        Node::Sequence(sources) => {
            for source in sources.into_iter().rev() {
                merge_into(target, source)?;
            }
        }
        Node::Scalar(_) => bail!("only mappings can be merged with <<"),
    }
    Ok(())
}

pub fn parse(content: &str) -> Result<Node> {
    let mut loader = Loader {
        parser: Parser::new_from_str(content),
        anchors: HashMap::new(),
    };
    let mut document = None;
    loop {
        match loader.next()? {
            Event::StreamEnd => {
                return Ok(document.unwrap_or(Node::Scalar(None)));
            }
            Event::StreamStart | Event::DocumentEnd | Event::Nothing => {}
            Event::DocumentStart if document.is_some() => {
                bail!("expected a single YAML document")
            }
            Event::DocumentStart => {}
            event => document = Some(loader.node(event)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_keep_only_the_date() {
        assert_eq!(timestamp("2002-12-14").unwrap(), "2002-12-14");
    }

    #[test]
    fn datetimes_are_formatted_like_python() {
        assert_eq!(
            timestamp("2001-12-14t21:59:43.10-05:00").unwrap(),
            "2001-12-14 21:59:43.100000-05:00"
        );
        assert_eq!(
            timestamp("2001-12-15 2:59:43.10").unwrap(),
            "2001-12-15 02:59:43.100000"
        );
        assert_eq!(
            timestamp("2001-12-14 21:59:43 Z").unwrap(),
            "2001-12-14 21:59:43+00:00"
        );
        assert_eq!(
            timestamp("2001-12-14T21:59:43+5:30").unwrap(),
            "2001-12-14 21:59:43+05:30"
        );
    }

    #[test]
    fn impossible_dates_are_rejected() {
        assert!(timestamp("2001-02-30").is_err());
        assert!(timestamp("2001-13-01").is_err());
        assert!(timestamp("2001-12-14 24:00:00").is_err());
    }

    #[test]
    fn leap_days_exist_only_in_leap_years() {
        assert!(timestamp("2000-02-29").is_ok());
        assert!(timestamp("1900-02-29").is_err());
    }

    #[test]
    fn plain_scalars_resolve_to_their_python_text() {
        assert_eq!(
            plain("2002-12-14".to_owned()).unwrap().as_deref(),
            Some("2002-12-14")
        );
        assert_eq!(plain("0x1F".to_owned()).unwrap().as_deref(), Some("31"));
        assert_eq!(plain("1_000".to_owned()).unwrap().as_deref(), Some("1000"));
    }

    #[test]
    fn integers_follow_the_yaml_one_one_rules() {
        assert_eq!(integer("0b101").as_deref(), Some("5"));
        assert_eq!(integer("-0").as_deref(), Some("0"));
        assert_eq!(integer("1:30").as_deref(), Some("90"));
        assert_eq!(integer("017").as_deref(), Some("15"));
        assert_eq!(integer("abc"), None);
    }

    #[test]
    fn floats_are_formatted_like_python() {
        assert_eq!(float("1.5").as_deref(), Some("1.5"));
        assert_eq!(float("-.inf").as_deref(), Some("-inf"));
        assert_eq!(float(".nan").as_deref(), Some("nan"));
        assert_eq!(float("1:30.5").as_deref(), Some("90.5"));
    }
}
