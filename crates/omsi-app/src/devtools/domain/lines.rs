//! A line of a page that lists what was read of an object (Physics, World and the pages
//! like them): a label and its value, or a head over a group of them.

/// A line of such a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfoLine {
    pub label: String,
    pub value: String,
    head: bool,
}

impl InfoLine {
    /// A line that heads a group.
    pub fn head(label: impl Into<String>) -> InfoLine {
        InfoLine {
            label: label.into(),
            value: String::new(),
            head: true,
        }
    }

    /// A label and its value.
    pub fn of(label: impl Into<String>, value: impl Into<String>) -> InfoLine {
        InfoLine {
            label: label.into(),
            value: value.into(),
            head: false,
        }
    }

    /// Whether the line heads a group.
    pub fn is_head(&self) -> bool {
        self.head
    }
}

/// A yes or a no, as the pages write one.
pub fn yes_no(v: bool) -> &'static str {
    if v {
        "yes"
    } else {
        "no"
    }
}
