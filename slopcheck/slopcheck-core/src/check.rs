//! The four rule kinds, producing findings.

use std::collections::HashSet;

use serde_derive::Serialize;

use crate::rules::{Compiled, Rule, Severity};
use crate::tagger::{CoarseTag, PosInputToken, PosTagger};
use crate::text::{Doc, Paragraph};

#[derive(Clone, Copy)]
enum CodeSpanWeight {
    Zero,
    One,
}

impl CodeSpanWeight {
    fn as_usize(self) -> usize {
        match self {
            Self::Zero => 0,
            Self::One => 1,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub rule: String,
    pub severity: Severity,
    pub line: usize,
    pub col: usize,
    /// Display text: whitespace-collapsed, truncated to 60 chars with `…`.
    /// Density findings are prefixed `[paragraph] `.
    pub text: String,
    /// The enclosing sentence, whitespace-collapsed and capped at 160 chars.
    /// This is the context used by JSON consumers.
    pub sentence: String,
    /// Text-format excerpt, with an embedded finding span when applicable.
    pub excerpt: String,
    pub hint: String,
    pub kind: &'static str,
}

/// Collapse all whitespace runs to single spaces.
pub fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Truncate to 60 chars, appending `…` when truncated.
pub fn excerpt(s: &str) -> String {
    let mut out: String = s.chars().take(60).collect();
    if s.chars().count() > 60 {
        out.push('…');
    }
    out
}

pub fn display(s: &str) -> String {
    excerpt(&collapse(s))
}

const MAX_SENTENCE_CHARS: usize = 160;

fn collapse_with_boundaries(s: &str) -> (Vec<char>, Vec<usize>) {
    let source: Vec<char> = s.chars().collect();
    let mut collapsed = Vec::new();
    let mut boundaries = vec![0; source.len() + 1];
    let mut pending_space = false;

    for (index, &c) in source.iter().enumerate() {
        if c.is_whitespace() {
            pending_space = true;
            boundaries[index] = collapsed.len();
            continue;
        }
        if pending_space && !collapsed.is_empty() {
            collapsed.push(' ');
        }
        pending_space = false;
        boundaries[index] = collapsed.len();
        collapsed.push(c);
        boundaries[index + 1] = collapsed.len();
    }
    boundaries[source.len()] = collapsed.len();
    (collapsed, boundaries)
}

fn window_bounds(len: usize, focus: Option<(usize, usize)>, content_len: usize) -> (usize, usize) {
    if len <= content_len {
        return (0, len);
    }

    let Some((focus_start, focus_end)) = focus else {
        return (0, content_len);
    };
    let focus_start = focus_start.min(len);
    let focus_end = focus_end.min(len).max(focus_start);
    let focus_len = focus_end - focus_start;
    if focus_len >= content_len {
        return (
            focus_start.min(len - content_len),
            focus_start.min(len - content_len) + content_len,
        );
    }

    let spare = content_len - focus_len;
    let mut start = focus_start.saturating_sub(spare / 2);
    start = start.min(len - content_len);
    (start, start + content_len)
}

fn render_sentence(chars: &[char], focus: Option<(usize, usize)>, marked: bool) -> String {
    let marker_len = if marked && focus.is_some() { 4 } else { 0 };
    if chars.len() + marker_len <= MAX_SENTENCE_CHARS {
        return render_window(chars, (0, chars.len()), focus, marked);
    }

    // Reserve space for the two ellipses and, for a marked excerpt, both
    // delimiters. The window is therefore capped even after decoration.
    let content_len = MAX_SENTENCE_CHARS.saturating_sub(marker_len + 2);
    let (start, end) = window_bounds(chars.len(), focus, content_len);
    render_window(chars, (start, end), focus, marked)
}

fn render_window(
    chars: &[char],
    window: (usize, usize),
    focus: Option<(usize, usize)>,
    marked: bool,
) -> String {
    let (start, end) = window;
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }

    let local_focus = focus.and_then(|(focus_start, focus_end)| {
        let start = focus_start.max(start).min(end);
        let end = focus_end.max(start).min(window.1);
        (start <= end).then_some((start - window.0, end - window.0))
    });
    for offset in 0..=chars[start..end].len() {
        if marked && local_focus.is_some_and(|(focus_start, _)| offset == focus_start) {
            out.push_str(">>");
        }
        if marked && local_focus.is_some_and(|(_, focus_end)| offset == focus_end) {
            out.push_str("<<");
        }
        if offset < end - start {
            let c = chars[start + offset];
            out.push(c);
        }
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

fn whole_sentence_fields(sentence: &str) -> (String, String) {
    let (chars, _) = collapse_with_boundaries(sentence);
    (render_sentence(&chars, None, false), display(sentence))
}

fn span_fields(sentence: &str, start: usize, end: usize) -> (String, String) {
    let (chars, boundaries) = collapse_with_boundaries(sentence);
    let start = start.min(boundaries.len() - 1);
    let end = end.min(boundaries.len() - 1).max(start);
    let focus = (boundaries[start], boundaries[end]);
    (
        render_sentence(&chars, Some(focus), false),
        render_sentence(&chars, Some(focus), true),
    )
}

fn make_finding(
    rule: &Rule,
    line: usize,
    col: usize,
    text: String,
    sentence: String,
    excerpt: String,
    hint: String,
) -> Finding {
    Finding {
        rule: rule.id.clone(),
        severity: rule.severity,
        line,
        col,
        text,
        sentence,
        excerpt,
        hint,
        kind: rule.kind.as_str(),
    }
}

fn make_whole_sentence_finding(
    rule: &Rule,
    line: usize,
    col: usize,
    sentence: &str,
    hint: String,
) -> Finding {
    let (sentence_excerpt, printed_excerpt) = whole_sentence_fields(sentence);
    make_finding(
        rule,
        line,
        col,
        display(sentence),
        sentence_excerpt,
        printed_excerpt,
        hint,
    )
}

fn make_span_finding(
    rule: &Rule,
    line: usize,
    col: usize,
    sentence: &str,
    start: usize,
    end: usize,
    hint: String,
) -> Finding {
    let (sentence_excerpt, printed_excerpt) = span_fields(sentence, start, end);
    make_finding(
        rule,
        line,
        col,
        display(sentence_span_text(sentence, start, end)),
        sentence_excerpt,
        printed_excerpt,
        hint,
    )
}

/// Run every enabled rule over the document. Returned findings are in
/// document order, sorted by (line, col, rule id) for determinism.
pub fn run(rules: &[Rule], doc: &Doc) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut pos_tagger = None;
    for rule in rules.iter().filter(|r| r.enabled) {
        let before = findings.len();
        match &rule.compiled {
            Compiled::Regex {
                re,
                first_sentence_only,
            } => run_regex(rule, doc, re, *first_sentence_only, &mut findings),
            Compiled::Pair { re1, re2, window } => {
                run_pair(rule, doc, re1, re2, *window, &mut findings)
            }
            Compiled::Density { re, max } => run_density(rule, doc, re, *max, &mut findings),
            Compiled::ConsecutiveShort { max_words, min_run } => run_consecutive_short(
                rule,
                doc,
                *max_words,
                *min_run,
                CodeSpanWeight::One,
                &mut findings,
            ),
            Compiled::LongSentence { max_words } => {
                run_long_sentence(rule, doc, *max_words, &mut findings)
            }
            Compiled::Triad { re } => run_triad(rule, doc, re, &mut findings),
            Compiled::AphoristicCloser => run_aphoristic_closer(rule, doc, &mut findings),
            Compiled::Agency { animate, verbs } => {
                run_agency(rule, doc, animate, verbs, &mut pos_tagger, &mut findings)
            }
            Compiled::Preframe {
                work_nouns,
                eval_words,
                max_gap,
            } => run_preframe(
                rule,
                doc,
                work_nouns,
                eval_words,
                *max_gap,
                &mut pos_tagger,
                &mut findings,
            ),
        }
        if let Some(ex) = &rule.exclude {
            let mut i = before;
            while i < findings.len() {
                if ex.is_match(&findings[i].sentence) {
                    findings.remove(i);
                } else {
                    i += 1;
                }
            }
        }
    }
    findings
        .sort_by(|a, b| (a.line, a.col, a.rule.as_str()).cmp(&(b.line, b.col, b.rule.as_str())));
    findings
}

/// Split a sentence into word and punctuation tokens while retaining char
/// offsets into the sentence. The tagger itself accepts whitespace tokens, so
/// separating punctuation here is important for inputs such as `work:`.
fn tokenize_pos(text: &str) -> Vec<PosInputToken> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let mut word = chars[i].is_alphanumeric() || chars[i] == '\'' || chars[i] == '’';
        i += 1;
        if word {
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || chars[i] == '\''
                    || chars[i] == '’'
                    || chars[i] == '-')
            {
                i += 1;
            }
        }
        let end = i;
        let token_text: String = chars[start..end].iter().collect();
        if word
            && token_text
                .chars()
                .all(|c| c == '\'' || c == '’' || c == '-')
        {
            word = false;
        }
        tokens.push(PosInputToken {
            text: token_text,
            start,
            end,
            word,
        });
    }
    tokens
}

fn lower_word(token: &PosInputToken) -> String {
    token.text.to_lowercase()
}

fn contains_candidate(tokens: &[PosInputToken], candidates: &HashSet<String>) -> bool {
    tokens
        .iter()
        .filter(|token| token.word)
        .any(|token| candidates.contains(&lower_word(token)))
}

fn sentence_span_text(text: &str, start: usize, end: usize) -> &str {
    let start_byte = text
        .char_indices()
        .nth(start)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len());
    let end_byte = text
        .char_indices()
        .nth(end)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len());
    &text[start_byte..end_byte]
}

fn ensure_pos_tagger(slot: &mut Option<PosTagger>) -> &PosTagger {
    slot.get_or_insert_with(PosTagger::new)
}

/// True when every word token is capitalized apart from short function words
/// — the shape of a section heading or ToC row in plain-text RFC format.
/// Requires at least two word tokens so ordinary single-word lines and prose
/// sentences (only the first word capitalized) stay eligible.
fn is_title_case_heading(tokens: &[PosInputToken]) -> bool {
    const FUNCTION_WORDS: &[&str] = &[
        "of", "the", "a", "an", "and", "or", "for", "in", "to", "with", "on", "at", "by",
    ];
    let words: Vec<&PosInputToken> = tokens.iter().filter(|t| t.word).collect();
    if words.len() < 2 {
        return false;
    }
    let mut capitalized = 0usize;
    for t in &words {
        let mut chars = t.text.chars();
        let first = match chars.next() {
            Some(c) => c,
            None => return false,
        };
        if first.is_uppercase() || first.is_numeric() {
            capitalized += 1;
        } else if !FUNCTION_WORDS.contains(&t.text.to_lowercase().as_str()) {
            return false;
        }
    }
    // At least two capitalized words: "The server decides" has one and is prose.
    capitalized >= 2
}

fn run_agency(
    rule: &Rule,
    doc: &Doc,
    animate: &HashSet<String>,
    verbs: &HashSet<String>,
    tagger: &mut Option<PosTagger>,
    out: &mut Vec<Finding>,
) {
    for para in &doc.paragraphs {
        for &span in &para.sentences {
            let stext = doc.sentence_str(para, span);
            let tokens = tokenize_pos(stext);
            // Heading/ToC rows ("Copyright Notice", "Redact Claims") reach
            // here title-cased in plain-text RFC format; a capitalized plural
            // then tags as a verb and the row fires as noun+verb. A sentence
            // whose every word is capitalized (bar short function words) is a
            // heading, not prose — skip it.
            if is_title_case_heading(&tokens) {
                continue;
            }
            // If the sentence starts with a curated animate subject (in
            // particular whoever/anyone/nobody), nouns inside its relative or
            // complement clauses must not be reinterpreted as independent
            // inanimate subjects.
            if tokens
                .iter()
                .find(|token| token.word)
                .is_some_and(|token| animate.contains(&lower_word(token)))
            {
                continue;
            }
            if !contains_candidate(&tokens, verbs) && !contains_candidate(&tokens, animate) {
                continue;
            }
            let tags = ensure_pos_tagger(tagger).tag(&tokens);
            for (index, token) in tokens.iter().enumerate() {
                if !token.word
                    || matches!(tags[index].tag.as_str(), "NNP" | "NNPS")
                    || animate.contains(&lower_word(token))
                {
                    continue;
                }
                // The bundled tagger labels "median" as JJ even in the
                // determiner+noun position used by the contractual example.
                // Retain POS as the gate, with this narrow noun-phrase
                // recovery for an adjective-tagged head directly after a
                // determiner and directly before the action verb.
                let noun_phrase_recovery = tags[index].coarse == CoarseTag::Adj
                    && index > 0
                    && tags[index - 1].tag == "DT"
                    && tokens[index - 1].word;
                if tags[index].coarse != CoarseTag::Noun && !noun_phrase_recovery {
                    continue;
                }
                // A noun that is the object of a preposition is not the
                // sentence's subject ("implementers in different COUNTRIES
                // read..." must pair "read" with "implementers", never
                // "countries"). Walk back over the noun phrase; landing on a
                // preposition disqualifies the candidate.
                let mut back = index;
                let mut pp_object = false;
                while back > 0 {
                    back -= 1;
                    let t = &tokens[back];
                    if !t.word {
                        break;
                    }
                    match tags[back].tag.as_str() {
                        "IN" => {
                            pp_object = true;
                            break;
                        }
                        "DT" | "CD" | "PRP$" => continue,
                        _ if matches!(tags[back].coarse, CoarseTag::Adj | CoarseTag::Noun) => {
                            continue
                        }
                        _ => break,
                    }
                }
                if pp_object {
                    continue;
                }
                let mut verb_index = index + 1;
                let mut bridged_pps = 0;
                while verb_index < tokens.len() {
                    if !tokens[verb_index].word {
                        break;
                    }
                    if tags[verb_index].coarse == CoarseTag::Adv {
                        verb_index += 1;
                        continue;
                    }
                    // Bridge a prepositional phrase so "a sentence WITH TWO
                    // MUSTS hides ..." still pairs "sentence" with "hides".
                    if tags[verb_index].tag == "IN" && bridged_pps < 2 {
                        bridged_pps += 1;
                        verb_index += 1;
                        let mut consumed = 0;
                        while verb_index < tokens.len()
                            && consumed < 6
                            && tokens[verb_index].word
                            && !verbs.contains(&lower_word(&tokens[verb_index]))
                            && (matches!(
                                tags[verb_index].coarse,
                                CoarseTag::Adj | CoarseTag::Noun | CoarseTag::Adv
                            ) || matches!(tags[verb_index].tag.as_str(), "DT" | "CD" | "PRP$")
                                // Cited keywords/acronyms ("two MUSTs") are
                                // nouns in this register whatever the tagger
                                // guesses from the -s suffix.
                                || tokens[verb_index]
                                    .text
                                    .chars()
                                    .take(2)
                                    .filter(|c| c.is_ascii_uppercase())
                                    .count()
                                    == 2)
                        {
                            verb_index += 1;
                            consumed += 1;
                        }
                        continue;
                    }
                    // The lexicon outranks the tagger here: after a noun the
                    // bigram tagger reads "hides" as the plural noun, but a
                    // curated verbs-list hit in verb position is the signal.
                    let noun_reading_ok = tags[verb_index].coarse == CoarseTag::Noun
                        && verb_index > 0
                        && tokens[verb_index - 1].word
                        && tags[verb_index - 1].coarse != CoarseTag::Adj
                        && tags[verb_index - 1].tag != "DT";
                    if (tags[verb_index].coarse == CoarseTag::Verb || noun_reading_ok)
                        && verbs.contains(&lower_word(&tokens[verb_index]))
                    {
                        // A participle directly after a noun is commonly a
                        // reduced relative ("sentence read carefully"), not
                        // the finite agency verb this rule is looking for.
                        if matches!(tags[verb_index].tag.as_str(), "VB" | "VBG" | "VBN") {
                            break;
                        }
                        let (line, col) = doc.para_pos(para, span.0 + token.start);
                        out.push(make_span_finding(
                            rule,
                            line,
                            col,
                            stext,
                            token.start,
                            tokens[verb_index].end,
                            rule.hint.clone(),
                        ));
                    }
                    break;
                }
            }
        }
    }
}

fn run_preframe(
    rule: &Rule,
    doc: &Doc,
    work_nouns: &HashSet<String>,
    eval_words: &HashSet<String>,
    max_gap: usize,
    tagger: &mut Option<PosTagger>,
    out: &mut Vec<Finding>,
) {
    for para in &doc.paragraphs {
        for &span in &para.sentences {
            let stext = doc.sentence_str(para, span);
            let tokens = tokenize_pos(stext);
            if !contains_candidate(&tokens, work_nouns) && !contains_candidate(&tokens, eval_words)
            {
                continue;
            }
            let tags = ensure_pos_tagger(tagger).tag(&tokens);
            let limit = tokens
                .iter()
                .position(|token| !token.word && token.text == ":")
                .unwrap_or(tokens.len());
            let work: Vec<usize> = (0..limit)
                .filter(|&index| {
                    tokens[index].word
                        && tags[index].coarse == CoarseTag::Noun
                        && work_nouns.contains(&lower_word(&tokens[index]))
                })
                .collect();
            let eval: Vec<usize> = (0..limit)
                .filter(|&index| {
                    tokens[index].word
                        && matches!(tags[index].coarse, CoarseTag::Adj | CoarseTag::Adv)
                        && eval_words.contains(&lower_word(&tokens[index]))
                })
                .collect();
            let mut best: Option<(usize, usize, usize, usize, usize)> = None;
            for &work_index in &work {
                for &eval_index in &eval {
                    let left = work_index.min(eval_index);
                    let right = work_index.max(eval_index);
                    let gap = tokens[left + 1..right]
                        .iter()
                        .filter(|token| token.word)
                        .count();
                    if gap > max_gap {
                        continue;
                    }
                    let candidate = (gap, left, right, work_index, eval_index);
                    if best.is_none_or(|current| candidate < current) {
                        best = Some(candidate);
                    }
                }
            }
            if let Some((_, _, _, work_index, eval_index)) = best {
                let start = tokens[work_index].start.min(tokens[eval_index].start);
                let end = tokens[work_index].end.max(tokens[eval_index].end);
                let (line, col) = doc.para_pos(para, span.0 + start);
                out.push(make_span_finding(
                    rule,
                    line,
                    col,
                    stext,
                    start,
                    end,
                    rule.hint.clone(),
                ));
            }
        }
    }
}

fn each_sentence(doc: &Doc, first_only: bool, mut f: impl FnMut(&Paragraph, (usize, usize), &str)) {
    for (pi, para) in doc.paragraphs.iter().enumerate() {
        for (si, &span) in para.sentences.iter().enumerate() {
            if first_only && (pi > 0 || si > 0) {
                continue;
            }
            f(para, span, doc.sentence_str(para, span));
        }
    }
}

fn run_regex(
    rule: &Rule,
    doc: &Doc,
    re: &regex::Regex,
    first_sentence_only: bool,
    out: &mut Vec<Finding>,
) {
    each_sentence(doc, first_sentence_only, |para, span, stext| {
        for m in re.find_iter(stext) {
            let char_off = stext[..m.start()].chars().count();
            let char_end = stext[..m.end()].chars().count();
            let (line, col) = doc.para_pos(para, span.0 + char_off);
            out.push(make_span_finding(
                rule,
                line,
                col,
                stext,
                char_off,
                char_end,
                rule.hint.clone(),
            ));
        }
    });
}

fn run_pair(
    rule: &Rule,
    doc: &Doc,
    re1: &regex::Regex,
    re2: &regex::Regex,
    window: usize,
    out: &mut Vec<Finding>,
) {
    for para in &doc.paragraphs {
        let n = para.sentences.len();
        for i in 0..n {
            let first = doc.sentence_str(para, para.sentences[i]);
            if !re1.is_match(first) {
                continue;
            }
            for k in 1..=window {
                let j = i + k;
                if j >= n {
                    break;
                }
                let second_span = para.sentences[j];
                let second = doc.sentence_str(para, second_span);
                if re2.is_match(second) {
                    let (line, col) = doc.para_pos(para, second_span.0);
                    // The hint names the first sentence (the setup).
                    let (fline, fcol) = doc.para_pos(para, para.sentences[i].0);
                    let hint = format!(
                        "{} (pairs with sentence at {}:{}: \"{}\")",
                        rule.hint,
                        fline,
                        fcol,
                        display(first)
                    );
                    out.push(make_whole_sentence_finding(rule, line, col, second, hint));
                    break;
                }
            }
        }
    }
}

fn run_density(rule: &Rule, doc: &Doc, re: &regex::Regex, max: usize, out: &mut Vec<Finding>) {
    for para in &doc.paragraphs {
        let count = re.find_iter(&para.text).count();
        if count >= max {
            let (line, col) = doc.para_start(para);
            let sentence = whole_sentence_fields(&para.text).0;
            let text = format!("[paragraph] {}", excerpt(&collapse(&para.text)));
            out.push(make_finding(
                rule,
                line,
                col,
                text.clone(),
                sentence,
                text,
                rule.hint.clone(),
            ));
        }
    }
}

fn sentence_is_non_prose(s: &str) -> bool {
    let mut alphabetic = 0usize;
    let mut non_whitespace = 0usize;
    for c in s.chars() {
        if c.is_alphabetic() {
            alphabetic += 1;
        }
        if !c.is_whitespace() {
            non_whitespace += 1;
        }
    }

    // Keep the existing boundary for bare numbers, punctuation and masked
    // layout rows before applying the other structural checks.
    if alphabetic == 0 {
        return true;
    }
    if s.contains("+--") || s.contains('|') || s.contains('{') || s.contains('}') {
        return true;
    }

    // `alphabetic < non_whitespace - alphabetic` is the overflow-safe form
    // of alphabetic * 2 < non_whitespace. The four-token floor avoids
    // treating concise date/version prose as layout; the lowercase guard
    // keeps ordinary mixed-case prose out of this structural class.
    let tokens = s.split_whitespace().collect::<Vec<_>>();
    let has_arm6_shape = tokens.iter().any(|token| {
        is_ipv4_token(token)
            || is_ipv6ish_token(token)
            // The length floor spares "e.g."/"i.e." and arm-5 labels such as
            // "F.1."; it is a measured constraint, not cosmetic noise.
            || (token.chars().filter(|&c| c == '.').count() >= 2
                && token.chars().count() >= 6)
    });
    if s.chars().find(|c| !c.is_whitespace()) == Some(';') || has_arm6_shape {
        return true;
    }

    let has_lowercase = tokens
        .iter()
        .any(|token| token.chars().any(char::is_lowercase));
    if tokens.len() >= 4 && alphabetic < non_whitespace - alphabetic && !has_lowercase {
        return true;
    }

    let trimmed = s.trim();
    let mut fields = trimmed.split_whitespace();
    let first = fields.next();
    let second = fields.next();
    let is_cross_reference = fields.next().is_none()
        && first.is_some_and(|word| {
            ["section", "appendix", "figure", "table", "step"]
                .iter()
                .any(|label| word.eq_ignore_ascii_case(label))
        })
        && second.is_some_and(|word| !word.is_empty());
    if is_cross_reference {
        return true;
    }

    // Short labels such as F.1. and B.2. are splitter artifacts, not prose.
    // A digit makes a longer dotted label structural; only very short labels
    // are structural without one. Keep this deliberately ASCII so Unicode
    // punctuation or word characters are not absorbed accidentally.
    let is_bare_dotted_label = trimmed.chars().count() <= 8
        && trimmed.contains('.')
        && (trimmed.chars().any(|c| c.is_ascii_digit()) || trimmed.chars().count() <= 3)
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.');
    is_bare_dotted_label
}

fn is_ipv4_token(token: &str) -> bool {
    let token = token.strip_suffix('.').unwrap_or(token);
    let (address, port) = token
        .rsplit_once(':')
        .map_or((token, None), |(address, port)| (address, Some(port)));
    if port.is_some_and(|port| port.is_empty() || !port.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    let parts: Vec<&str> = address.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

fn is_ipv6ish_token(token: &str) -> bool {
    let token = token.trim_matches(|c| matches!(c, '[' | ']' | '(' | ')' | ',' | ';'));
    let token = token.strip_suffix('.').unwrap_or(token);
    token.matches(':').count() >= 2
        && token
            .split(':')
            .all(|group| group.is_empty() || group.chars().all(|c| c.is_ascii_hexdigit()))
}

/// A sentence "ends in a section number" when its last token is a bare dotted
/// number ("1.1.", "18.", "4.2"). Alone that shape is prose — timeline rows like
/// "February 16, 1978." and "Unicode 6.0." share it — so it only marks layout
/// via toc_chain_rows below, which requires a chain of them.
fn ends_in_section_number(s: &str) -> bool {
    let Some(token) = s.split_whitespace().last() else {
        return false;
    };
    let token = token.strip_suffix('.').unwrap_or(token);
    !token.is_empty()
        && token
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        && s.chars().any(|c| c.is_alphabetic())
}

/// ToC blocks merged into a paragraph produce fake "sentences" like
/// "Introduction 1.1." / "Overview 4.2.". Row-locally these are identical to
/// genuine timeline prose, so the discriminator is context: only a chain of
/// >= 3 consecutive number-tail sentences is layout. Timeline prose measured at
/// most 2 in a row (tyndale :486 "May 1992. RFC 1337."), ToC blocks have many.
fn toc_chain_rows(sentences: &[&str]) -> Vec<bool> {
    let flags: Vec<bool> = sentences
        .iter()
        .map(|sentence| ends_in_section_number(sentence))
        .collect();
    let mut toc = vec![false; flags.len()];
    let mut i = 0;
    while i < flags.len() {
        if flags[i] {
            let mut j = i;
            while j < flags.len() && flags[j] {
                j += 1;
            }
            if j - i >= 3 {
                toc[i..j].fill(true);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    toc
}

fn run_consecutive_short(
    rule: &Rule,
    doc: &Doc,
    max_words: usize,
    min_run: usize,
    code_span_weight: CodeSpanWeight,
    out: &mut Vec<Finding>,
) {
    for para in &doc.paragraphs {
        let mut run_start: Option<(usize, usize)> = None;
        let mut run_len = 0usize;
        let flush =
            |run_start: &mut Option<(usize, usize)>, run_len: usize, out: &mut Vec<Finding>| {
                if run_len >= min_run {
                    if let Some(span) = *run_start {
                        let (line, col) = doc.para_pos(para, span.0);
                        out.push(make_whole_sentence_finding(
                            rule,
                            line,
                            col,
                            doc.sentence_str(para, span),
                            rule.hint.clone(),
                        ));
                    }
                }
                *run_start = None;
            };
        let sentences: Vec<&str> = para
            .sentences
            .iter()
            .map(|&span| doc.sentence_str(para, span))
            .collect();
        let toc = toc_chain_rows(&sentences);
        for (index, &span) in para.sentences.iter().enumerate() {
            let sentence = sentences[index];
            if toc[index] || sentence_is_non_prose(sentence) {
                flush(&mut run_start, run_len, out);
                run_len = 0;
            } else if doc.sentence_word_count(para, span, code_span_weight.as_usize()) <= max_words
            {
                if run_len == 0 {
                    run_start = Some(span);
                }
                run_len += 1;
            } else {
                flush(&mut run_start, run_len, out);
                run_len = 0;
            }
        }
        flush(&mut run_start, run_len, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preframe_findings(input: &str, max_gap: usize) -> Vec<Finding> {
        let doc = Doc::build(input, false);
        let rule = Rule {
            id: "preframe".to_string(),
            severity: Severity::Info,
            hint: "test".to_string(),
            kind: crate::rules::Kind::Preframe,
            enabled: true,
            exclude: None,
            compiled: Compiled::Preframe {
                work_nouns: ["work", "result"].into_iter().map(str::to_string).collect(),
                eval_words: ["solid", "clear", "good"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                max_gap,
            },
        };
        run(&[rule], &doc)
    }

    fn staccato_findings(input: &str) -> Vec<Finding> {
        let doc = Doc::build(input, false);
        let rule = Rule {
            id: "staccato-fragments".to_string(),
            severity: Severity::Warn,
            hint: "test".to_string(),
            kind: crate::rules::Kind::Sentence,
            enabled: true,
            exclude: None,
            compiled: Compiled::ConsecutiveShort {
                max_words: 4,
                min_run: 3,
            },
        };
        let mut findings = Vec::new();
        run_consecutive_short(&rule, &doc, 4, 3, CodeSpanWeight::One, &mut findings);
        findings
    }

    #[test]
    fn non_prose_without_alphabetic_content_is_a_boundary() {
        assert!(sentence_is_non_prose("2010."));
        assert!(sentence_is_non_prose(". . ."));
    }

    #[test]
    fn ascii_art_rows_are_boundaries() {
        assert!(sentence_is_non_prose("root +-- child."));
        assert!(sentence_is_non_prose("left | right."));
    }

    #[test]
    fn braced_blocks_are_boundaries() {
        assert!(sentence_is_non_prose("{ \"so_id\": string, ; REQUIRED. }"));
        assert!(sentence_is_non_prose("field: value }"));
    }

    #[test]
    fn digit_heavy_rows_are_boundaries() {
        assert!(sentence_is_non_prose(
            "RRSIG DELEG 13 1 300 20260902000000 3600 IN DNSKEY"
        ));
        assert!(!sentence_is_non_prose("February 16, 1978."));
        assert!(!sentence_is_non_prose("March 12, 1989."));
        assert!(!sentence_is_non_prose("May 1992."));
        assert!(!sentence_is_non_prose("RFC 1337."));
        assert!(!sentence_is_non_prose("RRSIG 13 1234."));
        assert!(!sentence_is_non_prose("RRSIG DELEG 13 1 300 IN ds"));
    }

    #[test]
    fn dns_shaped_rows_are_hard_boundaries() {
        assert!(sentence_is_non_prose(
            "IN A 203.0.113.50 translator.example.com."
        ));
        assert!(sentence_is_non_prose("IN A 203.0.113.50:53."));
        assert!(sentence_is_non_prose("AAAA 2001:db8::1 host.example."));
        assert!(sentence_is_non_prose("; zone-file comment"));
        assert!(!sentence_is_non_prose("The example.com domain."));
    }

    #[test]
    fn cross_references_and_dotted_labels_are_boundaries() {
        for sentence in [
            "Section 4.",
            "appendix A.",
            "Figure 3.2",
            "ABC.1.",
            "B.2.",
            "a.",
            "iv.",
        ] {
            assert!(sentence_is_non_prose(sentence), "{sentence:?}");
        }
        assert!(!sentence_is_non_prose("Emoji."));
        assert!(!sentence_is_non_prose("NASA."));
        assert!(!sentence_is_non_prose("example."));
        assert!(!sentence_is_non_prose("ABC123"));
        assert!(!sentence_is_non_prose("The section describes it."));
    }

    #[test]
    fn toc_chains_are_layout_but_short_number_tail_chains_are_prose() {
        // A merged ToC block: >= 3 consecutive number-tail rows are layout.
        let findings = staccato_findings(
            "Introduction 1.1. Overview 4.2. Error Model 18. Security Considerations 19.",
        );
        assert!(findings.is_empty(), "ToC chain fired");
        // tyndale :486 shape — exactly 2 consecutive number-tails stay prose.
        let findings =
            staccato_findings("May 1992. RFC 1337. Bob Braden. A run of four short rows here.");
        assert_eq!(findings.len(), 1, "2-chain timeline run must fire");
        // tyndale :503 shape — "2010." is arm-1 layout, "Unicode 6.0." must not
        // chain with it into layout.
        let findings = staccato_findings(
            "2010. Unicode 6.0. Emoji. Emotional bandwidth. Global mobile substrate.",
        );
        assert_eq!(findings.len(), 1, ":503 shape must fire");
    }

    #[test]
    fn timeline_rows_ending_in_years_still_form_a_run() {
        let findings = staccato_findings(
            "February 16, 1978. 300-baud modem bulletin boards. Character limits.",
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].text, "February 16, 1978.");
        assert_eq!((findings[0].line, findings[0].col), (1, 1));
    }

    #[test]
    fn zone_and_cddl_rows_do_not_form_or_bridge_a_run() {
        let findings = staccato_findings(
            "First prose row. Second prose row. RRSIG DELEG 13 1 300 20260902000000 3600 IN DNSKEY. { \"so_id\": string, ; REQUIRED. } Third prose row.",
        );
        assert!(
            findings.is_empty(),
            "unexpected findings: {}",
            findings.len()
        );
    }

    #[test]
    fn dns_mdns_and_json_cddl_negative_fixtures_are_silent() {
        let fixtures = [
            (
                "DNS zone-file block",
                ";; ANSWER SECTION. IN A 203.0.113.50 translator.example.com. RRSIG DELEG 13 1 300 IN DS 20260101000000. ;; AUTHORITY SECTION.",
            ),
            (
                "mDNS PTR/SRV/TXT record block",
                "| _http._tcp.local. | PTR | service.local. |\n| _http._tcp.local. | SRV | 0 0 80 | host.local. |\n| _http._tcp.local. | TXT | path=/api |",
            ),
            (
                "JSON/CDDL field block",
                "{ \"so_id\": string, ; REQUIRED. } { \"type\": uint, ; REQUIRED. }",
            ),
        ];
        for (name, fixture) in fixtures {
            assert!(
                staccato_findings(fixture).is_empty(),
                "{name} produced a staccato finding"
            );
        }
    }

    #[test]
    fn section_labels_neither_anchor_nor_bridge_a_run() {
        let anchored = staccato_findings("Section 4. First prose. Second prose. Third prose.");
        assert_eq!(anchored.len(), 1);
        assert_eq!(anchored[0].text, "First prose.");

        let bridged = staccato_findings("First prose. Second prose. Section 4. Third prose.");
        assert!(bridged.is_empty(), "unexpected findings: {}", bridged.len());
    }

    #[test]
    fn art_rows_split_runs_and_finding_starts_at_first_prose_row() {
        let input = "Lead prose. | table row. First prose. Second prose. Third prose.";
        let findings = staccato_findings(input);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].text, "First prose.");
        assert_eq!(findings[0].line, 1);
        assert_eq!(findings[0].col, input.find("First prose").unwrap() + 1);
    }

    #[test]
    fn ordinary_telegraphic_prose_still_fires() {
        let findings = staccato_findings("Signal encodes. Coordinates transmit. Receiver expands.");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].text, "Signal encodes.");
    }

    #[test]
    fn bibliography_abbreviations_do_not_form_fake_short_rows() {
        let findings = staccato_findings("Proc. ACM Meas. Anal. Comput. Syst.");
        assert!(
            findings.is_empty(),
            "unexpected findings: {}",
            findings.len()
        );
    }

    #[test]
    fn preframe_adjacent_pair_fires_once() {
        let findings = preframe_findings("solid work.", 3);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].text, "solid work");
    }

    #[test]
    fn preframe_distant_pair_does_not_fire() {
        let findings = preframe_findings(
            "the work is carefully carefully carefully carefully carefully solid.",
            3,
        );
        assert!(
            findings.is_empty(),
            "unexpected findings: {}",
            findings.len()
        );
    }

    #[test]
    fn preframe_keeps_only_closest_leftmost_pair() {
        let findings = preframe_findings("clear work good result.", 3);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].text, "clear work");
        assert_eq!((findings[0].line, findings[0].col), (1, 1));
    }
}

fn run_long_sentence(rule: &Rule, doc: &Doc, max_words: usize, out: &mut Vec<Finding>) {
    for para in &doc.paragraphs {
        for &span in &para.sentences {
            let words = doc.sentence_word_count(para, span, CodeSpanWeight::Zero.as_usize());
            if words <= max_words {
                continue;
            }
            let (line, col) = doc.para_pos(para, span.0);
            out.push(make_whole_sentence_finding(
                rule,
                line,
                col,
                doc.sentence_str(para, span),
                rule.hint.clone(),
            ));
        }
    }
}

fn run_triad(rule: &Rule, doc: &Doc, re: &regex::Regex, out: &mut Vec<Finding>) {
    for para in &doc.paragraphs {
        for &span in &para.sentences {
            let stext = doc.sentence_str(para, span);
            for caps in re.captures_iter(stext) {
                let ok = [1usize, 2, 3].iter().all(|&g| {
                    let item = caps.get(g).map(|mm| mm.as_str()).unwrap_or("");
                    item.split_whitespace().count() <= 2 && !item.chars().any(|c| c.is_numeric())
                });
                if ok {
                    let (line, col) = doc.para_pos(para, span.0);
                    out.push(make_whole_sentence_finding(
                        rule,
                        line,
                        col,
                        stext,
                        rule.hint.clone(),
                    ));
                    break;
                }
            }
        }
    }
}

fn run_aphoristic_closer(rule: &Rule, doc: &Doc, out: &mut Vec<Finding>) {
    let Some(para) = doc.paragraphs.last() else {
        return;
    };
    // Alone in its paragraph.
    if para.sentences.len() != 1 {
        return;
    }
    let span = para.sentences[0];
    let text = doc.sentence_str(para, span);
    if doc.sentence_word_count(para, span, CodeSpanWeight::One.as_usize()) >= 9 {
        return;
    }
    if text.chars().any(|c| c.is_numeric()) {
        return;
    }
    let (line, col) = doc.para_start(para);
    out.push(make_whole_sentence_finding(
        rule,
        line,
        col,
        text,
        rule.hint.clone(),
    ));
}
