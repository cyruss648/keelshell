//! Credential line markers can straddle packets, JSON events and CLI frames.
//! The owner bounds raw input and replaces the preview with a redacted final
//! answer. Only a successfully completed protocol may flush ambiguous bytes.
use super::{MASK, credential_line, pending_token_bytes};
use zeroize::{Zeroize, Zeroizing};

#[derive(Default)]
pub(crate) struct LineFilter {
    marker_tail: Zeroizing<String>,
    pending_token: Zeroizing<String>,
    masked_line: bool,
    pem: Option<Zeroizing<String>>,
}

impl LineFilter {
    #[cfg(test)]
    pub(crate) fn tail_bytes(&self) -> usize {
        self.marker_tail.len()
    }

    pub(crate) fn feed(&mut self, raw: &str, secret: Option<&str>, last: bool) -> String {
        let mut output = String::new();
        for line in raw.split_inclusive('\n') {
            self.filter_line(line, secret, &mut output);
        }
        if last {
            output.push_str(&self.pending_token);
            self.pending_token.zeroize();
        }
        if last && let Some(pem) = self.pem.take() {
            // PEM labels and footers can span arbitrary frames. Redact the
            // bounded remainder once, never a growing block on every frame.
            let redactor = crate::Redactor::new(&[secret.unwrap_or_default()]);
            let shown = redactor.redact(&self.marker_tail).0;
            let sanitized = redactor.redact(&pem).0;
            if self.masked_line {
                if let Some((_, rest)) = sanitized.split_once('\n') {
                    output.push('\n');
                    output.push_str(rest);
                }
            } else if let Some(rest) = sanitized.strip_prefix(&shown) {
                output.push_str(rest);
            }
        }
        output
    }

    fn filter_line(&mut self, line: &str, secret: Option<&str>, output: &mut String) {
        if let Some(pem) = self.pem.as_mut() {
            pem.push_str(line);
            return;
        }
        let mut probe = Zeroizing::new(String::with_capacity(self.marker_tail.len() + line.len()));
        probe.push_str(&self.marker_tail);
        probe.push_str(line);
        // Even a previously masked line can introduce a multi-line PEM block.
        if let Some(start) = probe.find("-----BEGIN ") {
            // A header can start in the previous fragment. Only the part
            // before that header can still prefix the sanitized PEM block.
            self.marker_tail.truncate(start);
            self.pem = Some(probe);
            return;
        }
        if !self.masked_line {
            if credential_line(&probe) {
                self.pending_token.zeroize();
                output.push_str(MASK);
                self.masked_line = true;
            } else {
                let mut visible = std::mem::take(&mut self.pending_token);
                if let Some(secret) =
                    secret.filter(|value| !value.is_empty() && line.contains(value))
                {
                    visible.push_str(&line.replace(secret, MASK));
                } else {
                    visible.push_str(line);
                }
                // The preceding context includes previously held bytes. Only
                // withhold a suffix still present after exact replacement.
                let count = pending_token_bytes(&probe);
                let tail = &probe[probe.len() - count..];
                if count != 0
                    && let Some(ready) = visible.strip_suffix(tail)
                {
                    output.push_str(ready);
                    self.pending_token.push_str(tail);
                } else {
                    output.push_str(&visible);
                }
            }
        }
        self.marker_tail.zeroize();
        if !line.ends_with('\n') {
            // The longest token marker plus its eight-byte minimum and
            // preceding boundary fit in 32 bytes. Collapse long assignment
            // separators but preserve the difference between "api key" and
            // "api  key". A clipped ASCII word still needs a token boundary.
            let trimmed = probe.trim_end_matches([' ', '\t', '\'', '"']);
            let end = probe.len().min(trimmed.len() + 2);
            let start = probe.ceil_char_boundary(end.saturating_sub(31));
            if start > 0
                && probe
                    .as_bytes()
                    .get(start - 1)
                    .is_some_and(u8::is_ascii_alphanumeric)
            {
                self.marker_tail.push('0');
            }
            if let Some(tail) = probe.get(start..end) {
                self.marker_tail.push_str(tail);
            }
        }
        if self.masked_line && line.ends_with('\n') {
            output.push('\n');
            self.masked_line = false;
        }
    }
}
