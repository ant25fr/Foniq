//! Every `Message` has a real arm in `update_part_1..4`.
//!
//! The router is split in four chained `match`es. The last one lists, by
//! name, the messages the first three handle, so the compiler still rejects
//! a new `Message` nobody routed. What the compiler cannot see is a name in
//! that list with no arm behind it (the message would be dropped without a
//! word), so these tests read the sources and check it.

use std::collections::BTreeSet;

const MESSAGE: &str = include_str!("../message.rs");
const PARTS: [&str; 4] = [
    include_str!("update_part_1.rs"),
    include_str!("update_part_2.rs"),
    include_str!("update_part_3.rs"),
    include_str!("update_part_4.rs"),
];
const LIST_MARKER: &str = "// Handled by the parts before this one";

fn variants() -> BTreeSet<String> {
    // A Windows checkout may turn the source's line feeds into CRLF.
    let message = MESSAGE.replace("\r\n", "\n");
    let start = message.find("pub enum Message").expect("Message enum");
    let body = &message[start..];
    let end = body.find("\n}\n").expect("end of Message enum");
    body[..end]
        .lines()
        .skip(1)
        .filter_map(|line| {
            let rest = line.strip_prefix("    ")?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (name.chars().next()?.is_ascii_uppercase() && !rest.starts_with(' ')).then_some(name)
        })
        .collect()
}

/// The arms of one part (its explicit list of earlier messages excluded):
/// (variant names in the pattern, whether the arm takes the variant whole).
fn arms(part: &str) -> Vec<(Vec<String>, bool)> {
    let part = part.split(LIST_MARKER).next().unwrap_or(part);
    let mut out = Vec::new();
    let lines: Vec<&str> = part.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let indent = line.len() - line.trim_start().len();
        let starts_arm = indent == 12
            && (line.trim_start().starts_with("Message::")
                || line.trim_start().starts_with("message @")
                || line.trim_start().starts_with("other"));
        if !starts_arm {
            i += 1;
            continue;
        }
        let mut pattern = String::new();
        while i < lines.len() {
            pattern.push_str(lines[i]);
            pattern.push('\n');
            if lines[i].contains("=>") {
                break;
            }
            i += 1;
        }
        let pattern = pattern.split("=>").next().unwrap_or("").to_string();
        let guarded = pattern.contains(" if ");
        let pattern = pattern.split(" if ").next().unwrap_or("").to_string();
        let names: Vec<String> = pattern
            .split("Message::")
            .skip(1)
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect()
            })
            .collect();
        // Whole: nothing after the variant name but plain bindings.
        let whole = !guarded && {
            let mut ok = true;
            for chunk in pattern.split("Message::").skip(1) {
                let after: String = chunk
                    .chars()
                    .skip_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                let payload = after.split(['|', '=']).next().unwrap_or("");
                if payload.contains("::")
                    || payload.contains('"')
                    || payload.chars().any(|c| c.is_ascii_digit())
                    || payload
                        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .any(|word| word.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                {
                    ok = false;
                }
            }
            ok
        };
        out.push((names, whole));
        i += 1;
    }
    out
}

/// Messages that carry a `Result` are whole when both `Ok` and `Err` have an
/// arm (unguarded, binding anything inside).
fn result_messages() -> BTreeSet<String> {
    let mut ok = BTreeSet::new();
    let mut err = BTreeSet::new();
    for part in PARTS {
        let part = part.split(LIST_MARKER).next().unwrap_or(part);
        for chunk in part.split("Message::").skip(1) {
            let name: String = chunk
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let head: String = chunk.chars().take(120).collect();
            let head = head.split("=>").next().unwrap_or("");
            if head.contains(" if ") {
                continue;
            }
            let payload = &head[name.len().min(head.len())..];
            if payload.starts_with("(Ok(") && !payload.contains("::") {
                ok.insert(name);
            } else if payload.starts_with("(Err(") && !payload.contains("::") {
                err.insert(name);
            }
        }
    }
    ok.intersection(&err).cloned().collect()
}

#[test]
fn every_message_has_a_whole_arm_in_one_of_the_four_parts() {
    let mut handled: BTreeSet<String> = PARTS
        .iter()
        .flat_map(|part| arms(part))
        .filter(|(_, whole)| *whole)
        .flat_map(|(names, _)| names)
        .collect();
    handled.extend(result_messages());
    let missing: Vec<String> = variants().difference(&handled).cloned().collect();
    assert!(
        missing.is_empty(),
        "Messages with no arm that takes them whole (they would be dropped): {missing:?}"
    );
}

#[test]
fn the_list_in_the_last_part_names_only_messages_handled_before() {
    let before: BTreeSet<String> = PARTS[..3]
        .iter()
        .flat_map(|part| arms(part))
        .flat_map(|(names, _)| names)
        .collect();
    let list = PARTS[3].split(LIST_MARKER).nth(1).expect("the list");
    let listed: BTreeSet<String> = list
        .split("Message::")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect()
        })
        .collect();
    let unbacked: Vec<&String> = listed.difference(&before).collect();
    assert!(
        unbacked.is_empty(),
        "Listed as handled before, but no earlier part has an arm: {unbacked:?}"
    );
    assert!(!listed.is_empty());
}
