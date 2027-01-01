//! The four text rewrites partytime2 tries, in order, when fast-xml-parser's validator rejects a feed.

/// Pass 1: `xml.replace(/xmlns:/gm, ' xmlns:')`.
pub fn xmlns(s: &str) -> String {
    s.replace("xmlns:", " xmlns:")
}

/// Pass 2: CR, LF, VT, FF, NEL, LS and PS become spaces.
pub fn newlines(s: &str) -> String {
    s.chars()
        .map(|c| {
            if matches!(
                c,
                '\r' | '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            ) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Pass 3: every `&` becomes `&amp;`.
pub fn amp(s: &str) -> String {
    s.replace('&', "&amp;")
}

/// Pass 4: `<` and `>` become `&lt;` and `&gt;`.
pub fn ltgt(s: &str) -> String {
    s.replace('<', "&lt;").replace('>', "&gt;")
}
