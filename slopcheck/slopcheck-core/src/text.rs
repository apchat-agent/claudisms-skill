//! Markdown-aware segmentation: fences, inline code, front matter, quotes,
//! links, paragraphs, sentences.
//!
//! Strategy: mask skipped regions in place (non-newline characters become
//! spaces, newlines are preserved), so every character keeps its original
//! position and reported line/col are always against the ORIGINAL file.
//! Paragraphs and sentences are then built from the masked text, with an
//! offset map from flattened text back to masked chars.

use std::collections::HashSet;

const SENTINEL: usize = usize::MAX;

// Bibliography/venue abbreviations are case-sensitive whole tokens; the
// original splitter set below them stays case-insensitive — replacing it
// would silently change sentence counts for every rule (e.g. "etc." mid-
// sentence would start splitting again).
const ABBREVIATIONS: [&str; 36] = [
    "Proc", "Meas", "Anal", "Comput", "Syst", "Commun", "Trans", "Vol", "No", "pp", "Fig", "Figs",
    "Eq", "Sec", "Rev", "Stds", "Dept", "Univ", "Conf", "Symp", "Int", "Natl", "Acad", "Sci",
    "Eng", "Jr", "Sr", "Dr", "Mr", "Ms", "St", "vs", "cf", "al", "e.g", "i.e",
];

const ABBREVIATIONS_ANYCASE: [&str; 13] = [
    "e.g", "i.e", "etc", "vs", "dr", "mr", "mrs", "ms", "prof", "fig", "no", "cf", "approx",
];

pub struct Paragraph {
    /// Flattened text: the paragraph's lines joined with a single space.
    pub text: String,
    /// For each char of `text`, the masked-char index it came from
    /// (SENTINEL for the inserted joining spaces).
    map: Vec<usize>,
    /// Inline-code span identity for each char of `text`.
    inline_code: Vec<Option<usize>>,
    /// Byte offset of each char index in `text` (len = chars + 1).
    bytes: Vec<usize>,
    /// Sentence spans as char ranges in `text`.
    pub sentences: Vec<(usize, usize)>,
}

pub struct Doc {
    line_starts: Vec<usize>,
    pub paragraphs: Vec<Paragraph>,
}

impl Doc {
    pub fn build(src: &str, include_quotes: bool) -> Doc {
        let original: Vec<char> = src.chars().collect();
        let lines = split_lines(&original);
        let mut masked = original.clone();

        mask_front_matter(&lines, &original, &mut masked);
        mask_fenced_code(&lines, &original, &mut masked);
        mask_block_quotes(&lines, &original, &mut masked, include_quotes);
        let inline_code = mask_inline_code(&mut masked);
        mask_link_urls(&mut masked);

        let line_starts = lines.iter().map(|&(s, _)| s).collect();
        let paragraphs = build_paragraphs(&lines, &masked, &inline_code);

        Doc {
            line_starts,
            paragraphs,
        }
    }

    /// 1-based (line, col) in the original file for a masked char index.
    /// Col counts characters, not bytes.
    pub fn line_col(&self, masked_idx: usize) -> (usize, usize) {
        let line = match self.line_starts.binary_search(&masked_idx) {
            Ok(l) => l,
            Err(l) => l - 1,
        };
        (line + 1, masked_idx - self.line_starts[line] + 1)
    }

    /// 1-based (line, col) for a char index inside a paragraph's flat text.
    pub fn para_pos(&self, para: &Paragraph, char_idx: usize) -> (usize, usize) {
        if para.map.is_empty() {
            return (1, 1);
        }
        let mut ci = char_idx.min(para.map.len() - 1);
        while ci > 0 && para.map[ci] == SENTINEL {
            ci -= 1;
        }
        match para.map[ci] {
            SENTINEL => (1, 1),
            m => self.line_col(m),
        }
    }

    /// Paragraph start position in the original file.
    pub fn para_start(&self, para: &Paragraph) -> (usize, usize) {
        self.para_pos(para, 0)
    }

    /// Borrowed sentence text for a char span.
    pub fn sentence_str<'a>(&self, para: &'a Paragraph, span: (usize, usize)) -> &'a str {
        &para.text[para.bytes[span.0]..para.bytes[span.1]]
    }

    /// Count whitespace-delimited words in a sentence, with an explicit
    /// weight for masked inline-code spans. A span is counted at most once.
    pub fn sentence_word_count(
        &self,
        para: &Paragraph,
        span: (usize, usize),
        code_span_weight: usize,
    ) -> usize {
        let mut words = 0;
        let mut code_spans = HashSet::new();
        let mut in_word = false;

        for index in span.0..span.1 {
            if let Some(span_id) = para.inline_code[index] {
                if code_span_weight > 0 {
                    code_spans.insert(span_id);
                }
                in_word = false;
            } else {
                let is_whitespace = para.text[para.bytes[index]..para.bytes[index + 1]]
                    .chars()
                    .next()
                    .map_or(false, char::is_whitespace);
                if is_whitespace {
                    in_word = false;
                } else if !in_word {
                    words += 1;
                    in_word = true;
                }
            }
        }

        words + code_spans.len() * code_span_weight
    }
}

fn split_lines(chars: &[char]) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (i, c) in chars.iter().enumerate() {
        if *c == '\n' {
            lines.push((start, i));
            start = i + 1;
        }
    }
    lines.push((start, chars.len()));
    lines
}

fn line_text(chars: &[char], span: (usize, usize)) -> String {
    chars[span.0..span.1].iter().collect()
}

fn mask_span(masked: &mut [char], start: usize, end: usize) {
    let end = end.min(masked.len());
    for c in &mut masked[start..end] {
        if *c != '\n' {
            *c = ' ';
        }
    }
}

fn mask_line(masked: &mut [char], line: (usize, usize)) {
    mask_span(masked, line.0, line.1);
}

fn line_is_blank(masked: &[char], line: (usize, usize)) -> bool {
    masked[line.0..line.1].iter().all(|c| c.is_whitespace())
}

fn mask_front_matter(lines: &[(usize, usize)], original: &[char], masked: &mut [char]) {
    if lines.is_empty() || line_text(original, lines[0]).trim() != "---" {
        return;
    }
    for (li, &span) in lines.iter().enumerate().skip(1) {
        if line_text(original, span).trim() == "---" {
            for s in lines.iter().take(li + 1) {
                mask_line(masked, *s);
            }
            return;
        }
    }
    // No closing `---`: leave the document alone rather than masking everything.
}

fn fence_open(line: &str) -> Option<(char, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let t = line.trim_start_matches(' ');
    let ch = t.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let run = t.chars().take_while(|&c| c == ch).count();
    if run >= 3 {
        Some((ch, run))
    } else {
        None
    }
}

fn fence_close(line: &str, ch: char, len: usize) -> bool {
    let t = line.trim_start_matches(' ').trim_end();
    let run = t.chars().take_while(|&c| c == ch).count();
    run >= len && run == t.chars().count()
}

fn mask_fenced_code(lines: &[(usize, usize)], original: &[char], masked: &mut [char]) {
    let mut open: Option<(char, usize)> = None;
    for &span in lines.iter() {
        let text = line_text(original, span);
        match open {
            None => {
                // Skip lines already masked (front matter).
                if !text.trim().is_empty() && line_is_blank(masked, span) {
                    continue;
                }
                if let Some((ch, len)) = fence_open(&text) {
                    open = Some((ch, len));
                    mask_line(masked, span);
                }
            }
            Some((ch, len)) => {
                let closes = fence_close(&text, ch, len);
                mask_line(masked, span);
                if closes {
                    open = None;
                }
            }
        }
    }
    // An unclosed fence masks to end of input; the loop above already did that.
}

fn mask_block_quotes(
    lines: &[(usize, usize)],
    original: &[char],
    masked: &mut [char],
    include_quotes: bool,
) {
    if include_quotes {
        return;
    }
    for &span in lines {
        if line_is_blank(masked, span) {
            continue;
        }
        if line_text(original, span)
            .trim_start_matches(' ')
            .starts_with('>')
        {
            mask_line(masked, span);
        }
    }
}

fn mask_inline_code(masked: &mut [char]) -> Vec<Option<usize>> {
    let n = masked.len();
    let mut spans = vec![None; n];
    let mut next_span = 0;
    let mut i = 0;
    while i < n {
        if masked[i] != '`' {
            i += 1;
            continue;
        }
        let mut k = 0;
        while i + k < n && masked[i + k] == '`' {
            k += 1;
        }
        // Find the next run of exactly k backticks to close the span.
        let mut j = i + k;
        let mut close = None;
        while j < n {
            if masked[j] == '`' {
                let mut m = 0;
                while j + m < n && masked[j + m] == '`' {
                    m += 1;
                }
                if m == k {
                    close = Some(j + m);
                    break;
                }
                j += m;
            } else {
                j += 1;
            }
        }
        match close {
            Some(end) => {
                for span in &mut spans[i..end] {
                    *span = Some(next_span);
                }
                mask_span(masked, i, end);
                next_span += 1;
                i = end;
            }
            None => i += k,
        }
    }
    spans
}

fn mask_link_urls(masked: &mut [char]) {
    let n = masked.len();
    // `[text](url)`: lint the text, never the URL.
    let mut i = 0;
    while i < n {
        if masked[i] == ']' && i + 1 < n && masked[i + 1] == '(' {
            let mut j = i + 2;
            while j < n && masked[j] != ')' && masked[j] != '\n' {
                j += 1;
            }
            if j < n && masked[j] == ')' {
                mask_span(masked, i, j + 1);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    // Autolinks <https://…> and bare http(s):// URLs.
    i = 0;
    while i < n {
        let win = (i + 8).min(n);
        let lower: String = masked[i..win].iter().collect::<String>().to_lowercase();
        let starts_scheme = lower.starts_with("http://") || lower.starts_with("https://");
        if starts_scheme && masked[i] == '<' {
            let mut j = i + 1;
            while j < n && masked[j] != '>' && masked[j] != '\n' {
                j += 1;
            }
            if j < n && masked[j] == '>' {
                mask_span(masked, i, j + 1);
                i = j + 1;
                continue;
            }
        }
        let bare = starts_scheme && (i == 0 || !masked[i - 1].is_alphanumeric());
        if bare {
            let mut j = i;
            while j < n && !masked[j].is_whitespace() && masked[j] != ')' && masked[j] != '>' {
                j += 1;
            }
            mask_span(masked, i, j);
            i = j;
            continue;
        }
        i += 1;
    }
}

fn build_paragraphs(
    lines: &[(usize, usize)],
    masked: &[char],
    inline_code: &[Option<usize>],
) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut idx = 0;
    while idx < lines.len() {
        if line_is_blank(masked, lines[idx]) {
            idx += 1;
            continue;
        }
        let mut text = String::new();
        let mut map: Vec<usize> = Vec::new();
        let mut paragraph_inline_code: Vec<Option<usize>> = Vec::new();
        while idx < lines.len() && !line_is_blank(masked, lines[idx]) {
            if !text.is_empty() {
                text.push(' ');
                map.push(SENTINEL);
                paragraph_inline_code.push(None);
            }
            let (s, e) = lines[idx];
            // Trim the masked line: keep from first to last non-whitespace char.
            let mut start_off = None;
            let mut end_off = 0usize;
            for (off, &c) in masked[s..e].iter().enumerate() {
                if !c.is_whitespace() {
                    if start_off.is_none() {
                        start_off = Some(off);
                    }
                    end_off = off + 1;
                }
            }
            if let Some(so) = start_off {
                // Keep masked inline-code positions inside a non-code line so
                // the sentence counter can apply the selected span weight,
                // while a line containing only code remains skipped.
                let code_start = inline_code[s..e]
                    .iter()
                    .position(|span| span.is_some())
                    .map(|off| off.min(so));
                let code_end = inline_code[s..e]
                    .iter()
                    .rposition(|span| span.is_some())
                    .map(|off| (off + 1).max(end_off));
                let so = code_start.unwrap_or(so);
                let end_off = code_end.unwrap_or(end_off);
                for off in so..end_off {
                    text.push(masked[s + off]);
                    map.push(s + off);
                    paragraph_inline_code.push(inline_code[s + off]);
                }
            }
            idx += 1;
        }
        let bytes = char_byte_table(&text);
        let sentences = split_sentences(&text, &paragraph_inline_code);
        paragraphs.push(Paragraph {
            text,
            map,
            inline_code: paragraph_inline_code,
            bytes,
            sentences,
        });
    }
    paragraphs
}

fn char_byte_table(text: &str) -> Vec<usize> {
    let mut bytes = Vec::with_capacity(text.chars().count() + 1);
    let mut off = 0;
    bytes.push(0);
    for c in text.chars() {
        off += c.len_utf8();
        bytes.push(off);
    }
    bytes
}

fn split_sentences(text: &str, inline_code: &[Option<usize>]) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..n {
        let c = chars[i];
        if start.is_none() {
            if c.is_whitespace() && inline_code[i].is_none() {
                continue;
            }
            start = Some(i);
        }
        if c != '.' && c != '!' && c != '?' {
            continue;
        }
        let followed_by_break = i + 1 >= n || chars[i + 1].is_whitespace();
        if !followed_by_break {
            continue;
        }
        if c == '.' && split_exception(&chars, i) {
            continue;
        }
        let span = (start.unwrap(), i + 1);
        if contains_visible_text(&chars, inline_code, span) {
            spans.push(span);
        }
        start = None;
    }
    if let Some(s) = start {
        let span = (s, n);
        if contains_visible_text(&chars, inline_code, span) {
            spans.push(span);
        }
    }
    spans
}

fn contains_visible_text(
    chars: &[char],
    inline_code: &[Option<usize>],
    span: (usize, usize),
) -> bool {
    (span.0..span.1).any(|index| inline_code[index].is_none() && !chars[index].is_whitespace())
}

fn split_exception(chars: &[char], i: usize) -> bool {
    // Ellipsis: never split inside or at the tail of `...`.
    if i > 0 && chars[i - 1] == '.' {
        return true;
    }
    if i + 1 < chars.len() && chars[i + 1] == '.' {
        return true;
    }
    // A digit on both sides (3.5).
    if i > 0 && chars[i - 1].is_numeric() && i + 1 < chars.len() && chars[i + 1].is_numeric() {
        return true;
    }
    // A preceding single capital letter (A. Smith).
    if i > 0 && chars[i - 1].is_uppercase() && (i < 2 || !chars[i - 2].is_alphabetic()) {
        return true;
    }
    // Known abbreviations, matched case-sensitively as a whole token before
    // this period. The scan includes internal periods for e.g. and i.e.
    let mut j = i;
    while j > 0 && (chars[j - 1].is_alphabetic() || chars[j - 1] == '.') {
        j -= 1;
    }
    if j < i {
        let word: String = chars[j..i].iter().collect();
        if ABBREVIATIONS.contains(&word.as_str())
            || ABBREVIATIONS_ANYCASE.contains(&word.to_lowercase().as_str())
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::Doc;

    #[test]
    fn legacy_anycase_abbreviations_still_do_not_split() {
        let doc = Doc::build("It works etc. and continues fine.", false);
        assert_eq!(doc.paragraphs[0].sentences.len(), 1);
        let doc = Doc::build("See fig. 3 for details.", false);
        assert_eq!(doc.paragraphs[0].sentences.len(), 1);
    }

    #[test]
    fn bibliography_abbreviations_stay_in_one_sentence() {
        let doc = Doc::build("Proc. ACM Meas. Anal. Comput. Syst.", false);
        assert_eq!(doc.paragraphs.len(), 1);
        assert_eq!(doc.paragraphs[0].sentences.len(), 1);
        assert_eq!(
            &doc.paragraphs[0].text[0..doc.paragraphs[0].text.len()],
            "Proc. ACM Meas. Anal. Comput. Syst."
        );
    }
}
