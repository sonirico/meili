use std::collections::{HashMap, HashSet};

pub struct Label {
    pub id: String,
    pub name: String,
}

pub struct Summary {
    pub id: String,
    pub thread: String,
    pub message_id: String,
    pub in_reply_to: String, // Message-ID of the answered message, empty when there is none
    pub from: String,
    pub subject: String,
    pub date: String,
    pub labels: Vec<String>,
    pub attachments: Vec<String>, // file names, from the MIME parts
}

pub struct Page {
    pub items: Vec<Summary>,
    pub next: Option<String>,
}

#[derive(Clone)]
pub enum Selection {
    Label(String),
    Query(String),
    Thread(String),
}

pub enum Action {
    Archive,
    Trash,
    Delete,
    Label { id: String, remove: bool },
}

pub struct Attachment {
    pub name: String,
    pub data: Vec<u8>,
}

pub struct Message {
    pub body: String,
    pub attachments: Vec<Attachment>,
}

/// What a reply needs from the message it answers.
pub struct Parent {
    pub thread: String,
    pub message_id: String,
    pub references: Vec<String>,
    pub from: String,
    pub subject: String,
}

/// Puts the messages of one thread in reply order: each answer follows the message it answers.
/// Answers to the same message keep the order they came in.
pub fn thread_order(items: Vec<Summary>) -> Vec<Summary> {
    let known: HashSet<String> = items.iter().map(|s| s.message_id.clone()).collect();
    let mut answers: HashMap<String, Vec<Summary>> = HashMap::new();
    let mut stack = Vec::new();
    for s in items {
        if !s.in_reply_to.is_empty() && known.contains(&s.in_reply_to) {
            answers.entry(s.in_reply_to.clone()).or_default().push(s);
        } else {
            stack.push(s);
        }
    }
    stack.reverse();
    let mut ordered = Vec::new();
    while let Some(s) = stack.pop() {
        if let Some(found) = answers.remove(&s.message_id) {
            stack.extend(found.into_iter().rev());
        }
        ordered.push(s);
    }
    // Messages that answer each other in a loop hang from no root; keep them at the end.
    ordered.extend(answers.into_values().flatten());
    ordered
}

/// The reply depth of each message of a thread in reply order; 0 answers none of the others.
pub fn depths(items: &[Summary]) -> Vec<usize> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    items
        .iter()
        .map(|s| {
            let depth = match seen.get(s.in_reply_to.as_str()) {
                Some(parent) if !s.in_reply_to.is_empty() => parent + 1,
                _ => 0,
            };
            seen.insert(&s.message_id, depth);
            depth
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(message_id: &str, in_reply_to: &str) -> Summary {
        Summary {
            id: message_id.to_string(),
            thread: "t".to_string(),
            message_id: message_id.to_string(),
            in_reply_to: in_reply_to.to_string(),
            from: String::new(),
            subject: String::new(),
            date: String::new(),
            labels: Vec::new(),
            attachments: Vec::new(),
        }
    }

    fn ids(items: &[Summary]) -> Vec<&str> {
        items.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn thread_order_puts_each_answer_under_its_message() {
        let items = vec![
            summary("a", ""),
            summary("b", "a"),
            summary("c", "a"),
            summary("d", "b"),
        ];

        let ordered = thread_order(items);

        assert_eq!(ids(&ordered), ["a", "b", "d", "c"]);
    }

    #[test]
    fn thread_order_keeps_an_answer_to_a_missing_message_as_a_root() {
        let items = vec![summary("b", "gone"), summary("c", "b")];

        let ordered = thread_order(items);

        assert_eq!(ids(&ordered), ["b", "c"]);
    }

    #[test]
    fn thread_order_keeps_messages_that_answer_each_other() {
        let items = vec![summary("a", "b"), summary("b", "a")];

        let ordered = thread_order(items);

        assert_eq!(ordered.len(), 2);
    }

    #[test]
    fn depths_count_the_answers_above_each_message() {
        let items = vec![
            summary("a", ""),
            summary("b", "a"),
            summary("d", "b"),
            summary("c", "a"),
            summary("e", "gone"),
        ];

        assert_eq!(depths(&items), [0, 1, 2, 1, 0]);
    }
}
