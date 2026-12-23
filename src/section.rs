//! The parts of a page body under its markdown headings, so an agent reads
//! or renews one part of a long page instead of all of it.

use crate::error::{Result, invalid};
use std::ops::Range;

pub struct Section<'a> {
    pub level: usize,
    pub heading: &'a str,
    /// The heading line and all under it, up to the next heading of the
    /// same or a higher level.
    pub whole: Range<usize>,
    /// Where the text after the heading line starts.
    pub text: usize,
}

/// Every section of `body`, in order. A `#` line inside a code fence is no
/// heading.
pub fn sections(body: &str) -> Vec<Section<'_>> {
    let mut found: Vec<Section<'_>> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let text = line.trim();
        let mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| text.starts_with(mark));
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            _ => {}
        }
        if fence.is_some() || mark.is_some() {
            continue;
        }
        let level = line.bytes().take_while(|byte| *byte == b'#').count();
        if !(1..=6).contains(&level) || !line[level..].starts_with(' ') {
            continue;
        }
        for open in &mut found {
            if open.whole.end == usize::MAX && open.level >= level {
                open.whole.end = start;
            }
        }
        found.push(Section {
            level,
            heading: line[level..].trim(),
            whole: start..usize::MAX,
            text: at,
        });
    }
    for open in &mut found {
        open.whole.end = open.whole.end.min(body.len());
    }
    found
}

/// The one section `wanted` names: by its whole heading, or by a part of
/// it that no other heading holds. Letter case does not count.
pub fn find<'a>(key: &str, body: &'a str, wanted: &str) -> Result<Section<'a>> {
    let mut all = sections(body);
    let name = wanted.trim().trim_start_matches('#').trim().to_lowercase();
    let matching = |whole: bool| {
        all.iter()
            .enumerate()
            .filter(|(_, section)| {
                let heading = section.heading.to_lowercase();
                heading == name || (!whole && heading.contains(&name))
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    };
    let mut hits = matching(true);
    if hits.is_empty() && !name.is_empty() {
        hits = matching(false);
    }
    if let [only] = hits.as_slice() {
        return Ok(all.swap_remove(*only));
    }
    let named = |indexes: &mut dyn Iterator<Item = usize>| {
        indexes
            .map(|index| all[index].heading)
            .collect::<Vec<_>>()
            .join(" | ")
    };
    Err(invalid(
        "section",
        if hits.is_empty() {
            format!(
                "{key} has no section \"{wanted}\". Its sections: {}",
                named(&mut (0..all.len()))
            )
        } else {
            format!(
                "{key} has {} sections for \"{wanted}\": {}",
                hits.len(),
                named(&mut hits.iter().copied())
            )
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "Opening.\n\n## State\nOne.\n\n### Detail\nTwo.\n\n```\n# no heading\n```\n\n## State of tests\nThree.\n";

    fn shown(wanted: &str) -> String {
        find("k", BODY, wanted).map_or_else(
            |error| error.message.clone(),
            |section| BODY[section.whole].to_string(),
        )
    }

    #[test]
    fn a_section_runs_to_the_next_heading_of_its_level() {
        assert_eq!(sections(BODY).len(), 3);
        // The whole heading wins over a longer one that holds it.
        let state = shown("state");
        assert!(state.starts_with("## State\nOne."), "{state}");
        assert!(state.contains("# no heading"), "{state}");
        assert!(!state.contains("Three."), "{state}");
        assert!(shown("## Detail").starts_with("### Detail\nTwo."));
        assert_eq!(shown("tests"), "## State of tests\nThree.\n");
    }

    #[test]
    fn a_name_that_fits_none_or_several_lists_the_headings() {
        assert!(shown("Plan").ends_with("Its sections: State | Detail | State of tests"));
        assert!(shown("stat").contains("has 2 sections"));
        assert!(shown("").contains("has no section"));
    }
}
