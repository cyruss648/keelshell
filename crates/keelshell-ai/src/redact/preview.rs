//! Incremental guards for a display-only preview. The terminal response is
//! independently redacted as a whole before any suggestion can be reviewed.

use super::{MASK, Redactor, Zeroizing};

/// Holds partial matches for every credential bound to a single response.
///
/// Do not reuse the guard after a change of profile, draft, target or request.
/// An ambiguous suffix stays private until disambiguated by more text or
/// superseded by the independently redacted terminal reply.
pub struct PreviewRedactor {
    patterns: Vec<SecretPrefix>,
    lines: super::LineFilter,
    mask_on_line: bool,
}

impl PreviewRedactor {
    /// Freeze a copy of the known secrets. Empty and duplicate entries are ignored.
    pub fn new(secrets: &[&str]) -> Self {
        let values = Redactor::new(secrets).secrets;
        Self {
            lines: super::LineFilter::default(),
            mask_on_line: values.first().is_some_and(|value| !value.contains('\n')),
            patterns: values.into_iter().map(SecretPrefix::new).collect(),
        }
    }

    /// Mask exact credentials across UTF-8 fragment boundaries. Apply the same
    /// longest-first, non-overlapping replacements as the full redactor. A
    /// fragment exceeding the remaining display budget is rejected.
    pub fn push(&mut self, fragment: &str, remaining: usize) -> Option<String> {
        self.feed(fragment, false, remaining)
    }

    #[cfg(test)]
    pub(crate) fn pending_bytes(&self) -> (usize, usize) {
        (
            self.patterns.iter().map(SecretPrefix::pending_len).sum(),
            self.lines.tail_bytes(),
        )
    }

    // Only a validated child exit can release unmatched suffixes. For each
    // stage, drain the prefix held by earlier replacements before flushing it.
    pub(crate) fn feed(&mut self, input: &str, last: bool, remaining: usize) -> Option<String> {
        // A single-line value can be masked inside LineFilter before it
        // withholds short token payloads. Multi-line values must match the
        // actual output of that filter, including payloads released later.
        let mut text = Zeroizing::new(if self.mask_on_line {
            input.to_owned()
        } else {
            self.lines.feed(input, None, last)
        });
        for (index, pattern) in self.patterns.iter_mut().enumerate() {
            let (previous, ready) = if last {
                let (previous, _) = pattern.advance(None)?;
                (previous, text.len())
            } else {
                pattern.advance(Some(&text))?
            };
            if previous > 0 || ready < text.len() {
                let mut next = Zeroizing::new(String::with_capacity(previous + ready));
                next.push_str(pattern.secret.get(..previous)?);
                next.push_str(text.get(..ready)?);
                text = next;
            }
            if index == 0 && self.mask_on_line {
                text = Zeroizing::new(self.lines.feed(&text, Some(&pattern.secret), last));
            } else {
                mask_bounded(&mut text, &pattern.secret, remaining)?;
            }
        }
        (text.len() <= remaining).then(|| std::mem::take(&mut *text))
    }
}

pub(super) fn mask_bounded(
    text: &mut Zeroizing<String>,
    secret: &str,
    remaining: usize,
) -> Option<()> {
    if text.len() >= secret.len() && text.contains(secret) {
        if MASK.len() > secret.len() {
            let growth = text
                .matches(secret)
                .count()
                .saturating_mul(MASK.len() - secret.len());
            if text.len().saturating_add(growth) > remaining {
                return None;
            }
        }
        *text = Zeroizing::new(text.replace(secret, MASK));
    }
    Some(())
}

// A prefix table keeps repeated and overlapping matches linear in new input.
// Retain a count rather than copying a growing secret prefix across frames.
pub(crate) struct SecretPrefix {
    pub(crate) secret: Zeroizing<String>,
    fallback: Vec<usize>,
    matched: usize,
}

impl SecretPrefix {
    pub(crate) fn new(secret: &str) -> Self {
        let mut fallback = Vec::with_capacity(secret.len());
        fallback.push(0);
        let mut matched = 0;
        for byte in secret.bytes().skip(1) {
            matched = Self::step(secret.as_bytes(), &fallback, matched, byte);
            fallback.push(matched);
        }
        Self {
            secret: Zeroizing::new(secret.to_owned()),
            fallback,
            matched: 0,
        }
    }

    pub(crate) fn pending_len(&self) -> usize {
        self.matched
    }

    fn step(secret: &[u8], fallback: &[usize], mut matched: usize, byte: u8) -> usize {
        while matched > 0 && secret.get(matched) != Some(&byte) {
            matched = fallback[matched - 1];
        }
        matched + usize::from(secret.get(matched) == Some(&byte))
    }

    // HTTP rejects a complete credential. A CLI masks it and keeps reading.
    pub(crate) fn scan(&mut self, text: &str) -> bool {
        let mut found = false;
        for byte in text.bytes() {
            self.matched = Self::step(self.secret.as_bytes(), &self.fallback, self.matched, byte);
            if self.matched == self.secret.len() {
                self.matched = 0;
                found = true;
            }
        }
        found
    }

    // Return the byte counts to take from the previous prefix and from this
    // input. These slices still contain complete matches and MUST be masked.
    pub(crate) fn advance(&mut self, delta: Option<&str>) -> Option<(usize, usize)> {
        let previous = self.matched;
        let text = delta.unwrap_or_default();
        self.scan(text);
        if delta.is_none() {
            self.matched = 0;
        }
        let ready = previous
            .checked_add(text.len())?
            .checked_sub(self.matched)?;
        let from_previous = previous.min(ready);
        Some((from_previous, ready - from_previous))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_split_keeps_credentials_private_across_profiles_and_utf8() {
        let secrets = [
            "stream-secret",
            "stream",
            "密🔐",
            "abcd",
            "ab",
            "aba",
            "stream",
            "",
        ];
        for text in [
            "prefix stream-secret!",
            "密🔐与stream相邻!",
            "abaaba!",
            "abcdab!",
            "stream!",
        ] {
            let expected = Redactor::new(&secrets).redact(text).0;
            let boundaries: Vec<_> = text
                .char_indices()
                .map(|(i, _)| i)
                .chain([text.len()])
                .collect();
            for &first in &boundaries {
                for &second in boundaries.iter().filter(|&&i| i >= first) {
                    let mut filter = PreviewRedactor::new(&secrets);
                    let mut preview = String::new();
                    for fragment in [&text[..first], &text[first..second], &text[second..]] {
                        let Some(shown) = filter.push(fragment, 1024) else {
                            panic!("valid preview rejected")
                        };
                        preview.push_str(&shown);
                        assert!(expected.starts_with(&preview));
                    }
                    assert_eq!(preview, expected);
                }
            }
        }
    }

    #[test]
    fn retained_multiline_credentials_are_not_exposed_or_duplicated() {
        for secret in ["abc\ndef", "甲\r\n乙"] {
            let text = format!("{secret}!");
            for (index, _) in text.char_indices() {
                let mut guard = PreviewRedactor::new(&[secret, "xyz", secret, "abc", "xyz"]);
                assert_eq!(guard.patterns.len(), 3);
                let Some(first) = guard.push(&text[..index], 64) else {
                    panic!("first preview rejected")
                };
                assert!("[REDACTED]!".starts_with(&first));
                let Some(last) = guard.push(&text[index..], 64) else {
                    panic!("last preview rejected")
                };
                assert_eq!(first + &last, "[REDACTED]!");
            }
        }
    }

    #[test]
    fn released_token_suffix_cannot_reconstruct_a_multiline_secret() -> Result<(), &'static str> {
        let secret = "abc\nghp_XY";
        let mut guard = PreviewRedactor::new(&[secret]);
        let mut shown = guard.push(secret, 128).ok_or("preview rejected")?;
        shown.push_str(&guard.push("!", 128).ok_or("suffix rejected")?);
        assert_eq!(shown, "[REDACTED]!");
        Ok(())
    }

    #[test]
    fn multiline_marker_payload_stays_private_through_every_split_and_flush()
    -> Result<(), &'static str> {
        for secret in [
            "abc\nghp_XY",
            "甲\r\nAKIAabc",
            "a\nsk-X",
            "b\ngithub_pat_1234567",
        ] {
            for values in [
                vec![secret],
                vec![secret, "abc", "ghp_XY", "abc\nghp_X"],
                vec![secret, "unrelated-longer-single-line-value", "ghp_XY"],
            ] {
                for input in [secret.to_owned(), format!("{secret}!")] {
                    let expected = Redactor::new(&values).redact(&input).0;
                    let boundaries: Vec<_> = input
                        .char_indices()
                        .map(|(index, _)| index)
                        .chain([input.len()])
                        .collect();
                    for &left in &boundaries {
                        for &right in boundaries.iter().filter(|&&index| index >= left) {
                            let mut guard = PreviewRedactor::new(&values);
                            let mut shown = String::new();
                            for chunk in [&input[..left], &input[left..right], &input[right..]] {
                                shown.push_str(&guard.push(chunk, 128).ok_or("preview rejected")?);
                                assert!(expected.starts_with(&shown), "split {left}/{right}");
                            }
                            shown.push_str(&guard.feed("", true, 128).ok_or("flush rejected")?);
                            assert_eq!(shown, expected, "split {left}/{right}");
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn retained_multiline_marker_respects_remaining_preview_budget() {
        let secret = "a\nsk-X";
        for budget in [MASK.len() - 1, MASK.len()] {
            let mut guard = PreviewRedactor::new(&[secret]);
            assert_eq!(guard.push(secret, 0).as_deref(), Some(""));
            assert_eq!(
                guard.feed("", true, budget).as_deref(),
                (budget == MASK.len()).then_some(MASK)
            );
        }
    }

    #[test]
    fn preview_checks_mask_growth_and_does_not_release_ambiguous_suffix() {
        let mut guard = PreviewRedactor::new(&["123", "other"]);
        assert_eq!(guard.push("ok 12", 3).as_deref(), Some("ok "));
        assert_eq!(guard.push("3", MASK.len() - 1), None);
        let mut guard = PreviewRedactor::new(&["123", "other"]);
        assert_eq!(guard.push("3", 1).as_deref(), Some("3"));
        assert_eq!(guard.push("other", MASK.len()).as_deref(), Some(MASK));
    }
}
