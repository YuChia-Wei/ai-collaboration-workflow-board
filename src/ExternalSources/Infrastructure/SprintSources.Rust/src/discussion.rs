use crate::Parent;

#[derive(Clone, Debug)]
pub struct Card {
    pub parent: Parent,
    pub description: String,
    pub repro_steps: String,
    pub acceptance: String,
}

#[derive(Clone, Debug)]
pub struct Comment {
    pub author: String,
    pub created: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct CommentPage {
    pub comments: Vec<Comment>,
    pub next: Option<String>,
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "hellip" => Some('…'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = if let Some(hex) = number.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                number.parse().ok()?
            };
            char::from_u32(code)
        }
    }
}

// Plain text for native labels only. No HTML renderer, navigation or resource fetching.
pub(super) fn plain(mut source: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut unterminated = false;
    let mut count = 0;
    while let Some(mut c) = source.chars().next() {
        if count >= limit {
            out.push_str("…（已截短）");
            break;
        }
        source = &source[c.len_utf8()..];
        if c == '<'
            && !unterminated
            && source.starts_with(|a: char| a.is_ascii_alphabetic() || matches!(a, '/' | '!'))
        {
            if let Some((tag, tail)) = source.split_once('>') {
                let tag = tag
                    .trim_start_matches('/')
                    .split([' ', '/', '\r', '\n', '\t'])
                    .next()
                    .unwrap_or_default();
                source = tail;
                if tag.len() > 6
                    || !matches!(
                        tag.to_ascii_lowercase().as_str(),
                        "br" | "p" | "div" | "li" | "tr" | "hr" | "pre" | "h1" | "h2" | "h3"
                    )
                    || out.is_empty()
                    || out.ends_with('\n')
                {
                    continue;
                }
                c = '\n';
            } else {
                unterminated = true;
            }
        } else if c == '&'
            && let Some(end) = source.as_bytes().iter().take(12).position(|&x| x == b';')
            && let Some(decoded) = entity(&source[..end])
        {
            c = decoded;
            source = &source[end + 1..];
        }
        if !c.is_control() || matches!(c, '\n' | '\t') {
            out.push(c);
            count += 1;
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::plain;
    #[test]
    fn text_keeps_unicode_comparisons_and_bounded_line_breaks() {
        assert_eq!(
            plain("a < 3<br />&#x53F0;&#28771; <b>1</b>", 100),
            "a < 3\n台灣 1"
        );
        assert_eq!(plain("👩你好", 2), "👩你…（已截短）");
    }
}
