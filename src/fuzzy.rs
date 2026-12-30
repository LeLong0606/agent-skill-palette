//! Zero-dependency fuzzy subsequence & word-boundary scorer for skill names.

/// Score `query` against `target`. Returns `None` when `query` is not a subsequence
/// (case-insensitive) of `target`. Higher scores indicate stronger matches, prioritizing
/// exact matches, full-word prefixes, and word-boundary acronym hits (e.g. `cr` -> `code-review`).
pub fn fuzzy_score(query: &str, target: &str) -> Option<i64> {
    if query.is_ascii() && target.is_ascii() {
        return fuzzy_score_ascii(query.as_bytes(), target.as_bytes());
    }
    fuzzy_score_unicode(query, target)
}

#[inline]
fn is_boundary_byte(b: u8) -> bool {
    matches!(b, b'-' | b'_' | b'/' | b' ' | b'.')
}

#[inline]
fn trim_ascii_bytes(bytes: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &bytes[start..end]
}

fn fuzzy_score_ascii(query: &[u8], target: &[u8]) -> Option<i64> {
    let q = trim_ascii_bytes(query);
    if q.is_empty() {
        return Some(0);
    }
    if target.len() < q.len() {
        return None;
    }

    let eq_bytes = |a: &[u8], b: &[u8]| -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| x.eq_ignore_ascii_case(&y))
    };

    let mut stack_buf = [0usize; 128];
    let mut heap_buf: Vec<usize> = Vec::new();
    let pos_buf: &mut [usize] = if q.len() <= stack_buf.len() {
        &mut stack_buf[..q.len()]
    } else {
        heap_buf.resize(q.len(), 0);
        &mut heap_buf[..q.len()]
    };

    let mut best_score: Option<i64> = None;
    for prefer_boundary in [true, false] {
        let mut pos_len = 0usize;
        let mut t_idx = 0usize;
        for &qb_raw in q {
            let qb = qb_raw.to_ascii_lowercase();
            let mut found = None;
            let mut first_match = None;
            while t_idx < target.len() {
                if target[t_idx].to_ascii_lowercase() == qb {
                    if first_match.is_none() {
                        first_match = Some(t_idx);
                    }
                    if !prefer_boundary || t_idx == 0 || is_boundary_byte(target[t_idx - 1]) {
                        found = Some(t_idx);
                        t_idx += 1;
                        break;
                    }
                }
                t_idx += 1;
            }
            if let Some(pos) = found {
                pos_buf[pos_len] = pos;
                pos_len += 1;
            } else if prefer_boundary && let Some(first) = first_match {
                pos_buf[pos_len] = first;
                pos_len += 1;
                t_idx = first + 1;
            } else {
                pos_len = 0;
                break;
            }
        }
        if pos_len == q.len() {
            let sc = score_positions_ascii(q, target, pos_buf, &eq_bytes);
            best_score = Some(best_score.map_or(sc, |prev| prev.max(sc)));
        }
    }

    for start in 0..=target.len().saturating_sub(q.len()) {
        if eq_bytes(&target[start..start + q.len()], q) {
            for (offset, slot) in pos_buf.iter_mut().enumerate() {
                *slot = start + offset;
            }
            let sc = score_positions_ascii(q, target, pos_buf, &eq_bytes);
            best_score = Some(best_score.map_or(sc, |prev| prev.max(sc)));
        }
    }

    best_score
}

fn score_positions_ascii(
    q: &[u8],
    t: &[u8],
    positions: &[usize],
    eq_bytes: &impl Fn(&[u8], &[u8]) -> bool,
) -> i64 {
    let mut score = 0i64;
    if eq_bytes(t, q) {
        score += 120;
    } else if t.len() > q.len()
        && matches!(t[q.len()], b'-' | b'_')
        && eq_bytes(&t[..q.len()], q)
    {
        score += 75;
    } else if t.len() >= q.len() && eq_bytes(&t[..q.len()], q) {
        score += 30;
    }

    let mut all_boundary = !positions.is_empty();
    let mut prev: Option<usize> = None;

    for &pos in positions {
        let boundary = pos == 0 || is_boundary_byte(t[pos - 1]);
        if boundary {
            score += 35;
        } else {
            all_boundary = false;
        }
        if let Some(p) = prev {
            let gap = pos.saturating_sub(p + 1) as i64;
            if gap == 0 {
                score += 8;
            } else {
                score -= gap;
            }
        }
        prev = Some(pos);
    }

    if all_boundary && positions.len() >= 2 {
        score += 35;
    }

    score
}

fn fuzzy_score_unicode(query: &str, target: &str) -> Option<i64> {
    let q_lc = query.trim().to_ascii_lowercase();
    if q_lc.is_empty() {
        return Some(0);
    }
    let t_lc = target.to_ascii_lowercase();

    let q_chars: Vec<char> = q_lc.chars().collect();
    let t_chars: Vec<char> = t_lc.chars().collect();

    if t_chars.len() < q_chars.len() {
        return None;
    }

    let is_boundary = |idx: usize| -> bool {
        idx == 0 || matches!(t_chars[idx - 1], '-' | '_' | '/' | ' ' | '.')
    };

    // Prefer greedy alignment picking word-boundary occurrences when available,
    // plus every contiguous substring match so e.g. `"plan"` aligns cleanly inside `"project-plan"`.
    let mut best_score: Option<i64> = None;
    for prefer_boundary in [true, false] {
        let mut positions = Vec::with_capacity(q_chars.len());
        let mut t_idx = 0usize;
        for &qc in &q_chars {
            let mut found = None;
            let mut first_match = None;
            while t_idx < t_chars.len() {
                if t_chars[t_idx] == qc {
                    if first_match.is_none() {
                        first_match = Some(t_idx);
                    }
                    if !prefer_boundary || is_boundary(t_idx) {
                        found = Some(t_idx);
                        t_idx += 1;
                        break;
                    }
                }
                t_idx += 1;
            }
            if let Some(pos) = found {
                positions.push(pos);
            } else if prefer_boundary && let Some(first) = first_match {
                positions.push(first);
                t_idx = first + 1;
            } else {
                positions.clear();
                break;
            }
        }
        if positions.len() == q_chars.len() {
            let sc = score_positions(&q_lc, &t_lc, &t_chars, &positions);
            best_score = Some(best_score.map_or(sc, |prev| prev.max(sc)));
        }
    }

    for start in 0..=t_chars.len().saturating_sub(q_chars.len()) {
        if t_chars[start..start + q_chars.len()] == q_chars[..] {
            let positions: Vec<usize> = (start..start + q_chars.len()).collect();
            let sc = score_positions(&q_lc, &t_lc, &t_chars, &positions);
            best_score = Some(best_score.map_or(sc, |prev| prev.max(sc)));
        }
    }

    best_score
}

fn score_positions(q_lc: &str, t_lc: &str, t_chars: &[char], positions: &[usize]) -> i64 {
    let mut score = 0i64;
    if t_lc == q_lc {
        score += 120;
    } else if t_lc.starts_with(&format!("{q_lc}-")) || t_lc.starts_with(&format!("{q_lc}_")) {
        score += 75;
    } else if t_lc.starts_with(q_lc) {
        score += 30;
    }

    let mut all_boundary = !positions.is_empty();
    let mut prev: Option<usize> = None;

    for &pos in positions {
        let boundary = pos == 0 || matches!(t_chars[pos - 1], '-' | '_' | '/' | ' ' | '.');
        if boundary {
            score += 35;
        } else {
            all_boundary = false;
        }
        if let Some(p) = prev {
            let gap = pos.saturating_sub(p + 1) as i64;
            if gap == 0 {
                score += 8;
            } else {
                score -= gap;
            }
        }
        prev = Some(pos);
    }

    if all_boundary && positions.len() >= 2 {
        score += 35;
    }

    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_wins() {
        let exact = fuzzy_score("plan", "plan").unwrap();
        let prefix = fuzzy_score("plan", "plan-mode").unwrap();
        assert!(exact > prefix);
    }

    #[test]
    fn acronym_beats_partial_prefix() {
        let acronym = fuzzy_score("cr", "code-review").expect("cr matches code-review");
        let partial = fuzzy_score("cr", "create-branch").expect("cr matches create-branch");
        assert!(
            acronym > partial,
            "expected code-review ({acronym}) > create-branch ({partial})"
        );
    }

    #[test]
    fn mismatch_returns_none() {
        assert_eq!(fuzzy_score("xyz", "code-review"), None);
    }

    #[test]
    fn case_insensitive_matching() {
        assert_eq!(
            fuzzy_score("CR", "Code-Review"),
            fuzzy_score("cr", "code-review")
        );
    }

    #[test]
    fn contiguous_word_match_beats_gapped_boundary() {
        let s1 = fuzzy_score("plan", "project-plan").unwrap();
        let s2 = fuzzy_score("plan", "alpha-plan").unwrap();
        assert_eq!(s1, s2, "project-plan and alpha-plan both have contiguous -plan");
    }

    #[test]
    fn ascii_fast_path_matches_unicode_scorer_exactly() {
        let cases = [
            ("plan", "plan"),
            ("plan", "plan-mode"),
            ("plan", "plan_mode"),
            ("plan", "project-plan"),
            ("cr", "code-review"),
            ("cr", "create-branch"),
            ("git", "git-push"),
            ("xyz", "code-review"),
            ("  CR  ", "Code-Review"),
            ("ui", "ui-ux-pro-max"),
            ("long-tool", "very-long-skill-name-with-many-segments"),
        ];
        for (q, t) in cases {
            assert_eq!(
                fuzzy_score(q, t),
                fuzzy_score_unicode(q, t),
                "parity mismatch for q={q:?}, t={t:?}"
            );
        }
    }
}
