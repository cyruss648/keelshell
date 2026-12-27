//! Show control characters and selected invisible characters during review.

fn needs_escape(ch: char) -> bool {
    // Keep LF as a real line break. Mirror the format controls in
    // keelshell_core's server_archive::validate_format_characters and add
    // the combining grapheme joiner, line/paragraph separators and U+2065.
    // Ordinary combining marks and emoji variation selectors stay readable.
    (ch.is_control() && ch != '\n')
        || matches!(u32::from(ch),
            0x00ad | 0x034f | 0x0600..=0x0605 | 0x061c | 0x06dd | 0x070f
            | 0x0890..=0x0891 | 0x08e2 | 0x180e | 0x200b..=0x200f
            | 0x2028..=0x202e | 0x2060..=0x206f
            | 0xfeff | 0xfff9..=0xfffb | 0x110bd | 0x110cd
            | 0x13430..=0x13455 | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a
            | 0xe0001 | 0xe0020..=0xe007f)
}

/// Display escapes only; execution always retains the original immutable bytes.
pub(crate) fn visible_command(command: &str) -> String {
    let mut visible = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(ch) = chars.next() {
        // Reserve the escape introducer, including in literal "\u{005c}".
        // Test the original suffix once. Ordinary paths and runs of other
        // backslashes stay readable and generated escapes are never re-escaped.
        if (ch == '\\' && chars.as_str().starts_with("u{")) || needs_escape(ch) {
            visible.push_str(&format!("\\u{{{:04x}}}", u32::from(ch)));
        } else {
            visible.push(ch);
        }
    }
    visible
}

#[cfg(test)]
mod tests {
    use super::visible_command;

    #[test]
    fn review_escapes_only_reserved_backslashes_and_hidden_characters() {
        for text in [
            r"dir C:\Users\运维\user\test.txt",
            r"\\server\share\users",
            r"printf '\t\n\x1b' | grep '\user'",
            "a\\\nb\n\\",
            "Cafe\u{0301} 中文 है ❤\u{fe0f} 😀",
        ] {
            assert_eq!(visible_command(text), text);
        }
        assert_eq!(visible_command("\t"), r"\u{0009}");
        assert_eq!(visible_command(r"\u{0009}"), r"\u{005c}u{0009}");
        assert_eq!(visible_command("\\\t"), r"\\u{0009}");
        assert_eq!(visible_command(r"\\u{0009}"), r"\\u{005c}u{0009}");
        assert_eq!(
            visible_command(r"\u{005c}u{0009}"),
            r"\u{005c}u{005c}u{0009}"
        );
        assert_eq!(
            visible_command("\r\n\u{2028}\u{2029}\u{202e}\u{feff}"),
            "\\u{000d}\n\\u{2028}\\u{2029}\\u{202e}\\u{feff}"
        );
        for ch in [
            '\u{034f}',
            '\u{0600}',
            '\u{0605}',
            '\u{06dd}',
            '\u{070f}',
            '\u{0890}',
            '\u{0891}',
            '\u{08e2}',
            '\u{180e}',
            '\u{2065}',
            '\u{fff9}',
            '\u{fffb}',
            '\u{110bd}',
            '\u{110cd}',
            '\u{13430}',
            '\u{13455}',
            '\u{1bca0}',
            '\u{1bca3}',
            '\u{1d173}',
            '\u{1d17a}',
            '\u{e0001}',
            '\u{e0020}',
            '\u{e0061}',
            '\u{e007f}',
        ] {
            let literal = format!("\\u{{{:04x}}}", u32::from(ch));
            assert_eq!(visible_command(&ch.to_string()), literal);
            assert_ne!(visible_command(&literal), literal);
        }
    }

    #[test]
    fn adjacent_literals_and_controls_never_share_a_preview() {
        let pieces = [
            "",
            "\\",
            "\\\\",
            "u{",
            "0009}",
            "u{0009}",
            r"\u{0009}",
            r"\u{005c}",
            "\t",
            "\0",
            "\u{202e}",
            r"\u{202e}",
            "\u{e007f}",
            r"\\u{e007f}",
            "\r",
            "\n",
            "中",
        ];
        let mut seen = std::collections::HashMap::new();
        for a in pieces {
            for b in pieces {
                for c in pieces {
                    let raw = format!("{a}{b}{c}");
                    if let Some(previous) = seen.insert(visible_command(&raw), raw.clone()) {
                        assert_eq!(previous, raw);
                    }
                }
            }
        }
    }
}
