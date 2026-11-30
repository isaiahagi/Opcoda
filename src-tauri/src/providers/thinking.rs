//! Separates `<think>…</think>` reasoning that some servers stream inside the reply text.

use super::Delta;

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

#[derive(Default)]
pub struct ThinkSplitter {
    inside: bool,
    pending: String,
    /// Only a tag at the very start of a reply opens reasoning, so code that mentions it is left alone.
    seen_text: bool,
}

impl ThinkSplitter {
    pub fn push(&mut self, chunk: &str) -> Vec<Delta> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            if self.inside {
                if let Some(pos) = self.pending.find(CLOSE) {
                    let before = self.pending[..pos].to_string();
                    self.pending.drain(..pos + CLOSE.len());
                    self.inside = false;
                    if !before.is_empty() {
                        out.push(Delta::Thinking(before));
                    }
                    continue;
                }
                let keep = partial_suffix(&self.pending, CLOSE);
                let emit: String = self.pending.drain(..self.pending.len() - keep).collect();
                if !emit.is_empty() {
                    out.push(Delta::Thinking(emit));
                }
                break;
            }
            if !self.seen_text {
                let trimmed = self.pending.trim_start();
                if trimmed.starts_with(OPEN) {
                    let skip = self.pending.len() - trimmed.len() + OPEN.len();
                    self.pending.drain(..skip);
                    self.inside = true;
                    continue;
                }
                if OPEN.starts_with(trimmed) {
                    break; // could still turn into the opening tag
                }
                self.seen_text = true;
            }
            if !self.pending.is_empty() {
                out.push(Delta::Content(std::mem::take(&mut self.pending)));
            }
            break;
        }
        out
    }

    pub fn finish(&mut self) -> Vec<Delta> {
        let rest = std::mem::take(&mut self.pending);
        if rest.is_empty() {
            Vec::new()
        } else if self.inside {
            vec![Delta::Thinking(rest)]
        } else {
            vec![Delta::Content(rest)]
        }
    }
}

/// Length of the longest suffix of `text` that is a prefix of `tag`.
fn partial_suffix(text: &str, tag: &str) -> usize {
    (1..tag.len()).rev().find(|&n| text.ends_with(&tag[..n])).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&str]) -> (String, String) {
        let mut s = ThinkSplitter::default();
        let mut deltas = Vec::new();
        for c in chunks {
            deltas.extend(s.push(c));
        }
        deltas.extend(s.finish());
        let mut content = String::new();
        let mut thinking = String::new();
        for d in deltas {
            match d {
                Delta::Content(t) => content.push_str(&t),
                Delta::Thinking(t) => thinking.push_str(&t),
            }
        }
        (content, thinking)
    }

    #[test]
    fn splits_tags_broken_across_chunks() {
        let (content, thinking) = run(&["<th", "ink>plan", " more</thi", "nk>Hello"]);
        assert_eq!(thinking, "plan more");
        assert_eq!(content, "Hello");
    }

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(
            run(&["Hi ", "<think> is a tag"]),
            ("Hi <think> is a tag".into(), String::new())
        );
        assert_eq!(run(&["<"]), ("<".into(), String::new()));
    }

    #[test]
    fn unterminated_reasoning_stays_reasoning() {
        assert_eq!(run(&["<think>half"]), (String::new(), "half".into()));
    }
}
