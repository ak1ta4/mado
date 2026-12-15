//! Unicode-aware fuzzy matching, acronym scoring, and frecency weighting.

/// Folds a single Unicode character to its lowercase ASCII equivalent when applicable.
#[must_use]
pub fn fold_char(c: char) -> char {
    match c {
        'A'..='Z' => c.to_ascii_lowercase(),
        'À'..='Å' | 'à'..='å' | 'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => 'a',
        'Ç' | 'ç' | 'Ć' | 'ć' | 'Č' | 'č' => 'c',
        'Ď' | 'ď' | 'Đ' | 'đ' => 'd',
        'È'..='Ë' | 'è'..='ë' | 'Ē' | 'ē' | 'Ĕ' | 'ĕ' | 'Ė' | 'ė' | 'Ę' | 'ę' | 'Ě' | 'ě' => {
            'e'
        }
        'Ğ' | 'ğ' | 'Ģ' | 'ģ' => 'g',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ' | 'ĩ' | 'Ī' | 'ī' | 'Į' | 'į' | 'İ' | 'ı' => 'i',
        'Ķ' | 'ķ' => 'k',
        'Ĺ' | 'ĺ' | 'Ļ' | 'ļ' | 'Ľ' | 'ľ' | 'Ł' | 'ł' => 'l',
        'Ñ' | 'ñ' | 'Ń' | 'ń' | 'Ņ' | 'ņ' | 'Ň' | 'ň' => 'n',
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō' | 'ō' | 'Ŏ' | 'ŏ' | 'Ő' | 'ő' => 'o',
        'Ŕ' | 'ŕ' | 'Ř' | 'ř' => 'r',
        'Ś' | 'ś' | 'Ş' | 'ş' | 'Š' | 'š' | 'ß' => 's',
        'Ţ' | 'ţ' | 'Ť' | 'ť' => 't',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ' | 'ũ' | 'Ū' | 'ū' | 'Ŭ' | 'ŭ' | 'Ů' | 'ů' | 'Ű' | 'ű' => {
            'u'
        }
        'Ý' | 'ý' | 'ÿ' | 'Ÿ' => 'y',
        'Ź' | 'ź' | 'Ż' | 'ż' | 'Ž' | 'ž' => 'z',
        other => other.to_ascii_lowercase(),
    }
}

/// Folds a string to lowercase with Unicode Latin accents stripped.
#[must_use]
pub fn fold_str(input: &str) -> String {
    input.chars().map(fold_char).collect()
}

#[derive(Debug, Clone, Copy)]
struct CandidateChar {
    folded: char,
    is_word_start: bool,
}

fn tokenize_candidate(candidate: &str) -> Vec<CandidateChar> {
    let mut out = Vec::with_capacity(candidate.len());
    let mut prev_sep = true;
    let mut prev_lower = false;

    for ch in candidate.chars() {
        let is_sep = matches!(ch, ' ' | '-' | '_' | '.' | '/' | '\\' | ':');
        let is_word_start = !is_sep && (prev_sep || (prev_lower && ch.is_uppercase()));
        out.push(CandidateChar {
            folded: fold_char(ch),
            is_word_start,
        });
        prev_sep = is_sep;
        prev_lower = ch.is_lowercase();
    }
    out
}

/// Computes a fuzzy match score for `query` against `candidate`.
///
/// Returns `None` if `query` is not a subsequence of `candidate` (after accent folding and
/// case-folding). Higher scores indicate better matches (prefix, word-boundary/acronym,
/// consecutive characters, and shorter candidates are preferred).
const NEG_INF: i64 = i64::MIN / 4;

#[must_use]
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    let query_chars: Vec<char> = query
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold_char)
        .collect();

    if query_chars.is_empty() {
        return Some(0);
    }

    let cand_chars = tokenize_candidate(candidate);
    let q_len = query_chars.len();
    let c_len = cand_chars.len();
    if q_len > c_len {
        return None;
    }

    // DP table: `best[qi][ci]` = best score matching `query_chars[0..=qi]` ending at `ci`.
    // Track `NEG_INF` for unreachable states.
    let mut prev_row = vec![NEG_INF; c_len];
    let mut curr_row = vec![NEG_INF; c_len];

    for (ci, cand) in cand_chars.iter().enumerate() {
        if cand.folded == query_chars[0] {
            let mut score = 10_i64;
            if ci == 0 {
                score += 25;
            } else if cand.is_word_start {
                score += 20;
            } else {
                score -= i64::try_from(ci).unwrap_or(i64::MAX);
            }
            prev_row[ci] = score;
        }
    }

    for &q_ch in &query_chars[1..] {
        curr_row.fill(NEG_INF);
        // Running best from `prev_row` with gap penalty from `prev_ci` to `ci`.
        let mut best_prev = NEG_INF;
        let mut best_prev_ci = 0_usize;

        for (ci, cand) in cand_chars.iter().enumerate() {
            if cand.folded == q_ch && best_prev > NEG_INF / 2 {
                let is_consecutive = ci == best_prev_ci + 1;
                let gap = i64::try_from((ci - best_prev_ci).saturating_sub(1)).unwrap_or(i64::MAX);
                let mut bonus = 10_i64 - gap.min(12);
                if is_consecutive {
                    bonus += 18;
                }
                if cand.is_word_start {
                    bonus += 20;
                }
                curr_row[ci] = best_prev + bonus;
            }

            if prev_row[ci] > NEG_INF / 2 {
                let candidate_prev = prev_row[ci];
                // Prefer the previous state even accounting for future gap.
                let ci_i64 = i64::try_from(ci).unwrap_or(i64::MAX);
                let best_i64 = i64::try_from(best_prev_ci).unwrap_or(i64::MAX);
                let adjusted_prev = candidate_prev + ci_i64;
                let adjusted_best = best_prev + best_i64;
                if best_prev <= NEG_INF / 2 || adjusted_prev > adjusted_best {
                    best_prev = candidate_prev;
                    best_prev_ci = ci;
                }
            }
        }

        core::mem::swap(&mut prev_row, &mut curr_row);
    }

    let best = prev_row.into_iter().filter(|&s| s > NEG_INF / 2).max()?;
    // Mild length preference so shorter exact/near-exact titles win ties.
    Some(best - i64::try_from(c_len).unwrap_or(i64::MAX))
}

/// Computes a deterministic frecency boost from launch count and last-used timestamp.
#[must_use]
pub fn frecency_weight(launch_count: u32, last_used_unix: u64, now_unix: u64) -> i64 {
    if launch_count == 0 {
        return 0;
    }
    let age_hours = now_unix.saturating_sub(last_used_unix) / 3600;
    let recency_mult = if age_hours < 1 {
        4_i64
    } else if age_hours < 24 {
        3
    } else if age_hours < 24 * 7 {
        2
    } else {
        1
    };
    i64::from(launch_count.min(100)) * 15 * recency_mult
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_folding_works() {
        assert_eq!(fold_str("Árbol Ñoño Café"), "arbol nono cafe");
        assert!(fuzzy_score("cafe", "Café").is_some());
        assert!(fuzzy_score("nono", "Ñoño").is_some());
        assert!(fuzzy_score("arbol", "Árbol").is_some());
    }

    #[test]
    fn acronym_and_word_boundary_matching() {
        let lol_score = fuzzy_score("lol", "League of Legends").unwrap();
        let non_acronym = fuzzy_score("lol", "Loyal Troll").unwrap();
        assert!(lol_score > non_acronym);

        let vs_score = fuzzy_score("vs", "Visual Studio Code").unwrap();
        let vs_worse = fuzzy_score("vs", "Canvas").unwrap();
        assert!(vs_score > vs_worse);

        assert!(fuzzy_score("xyz", "Visual Studio Code").is_none());
    }

    #[test]
    fn frecency_boost_increases_with_usage_and_recency() {
        let now = 1_700_000_000;
        let recent = frecency_weight(5, now - 600, now);
        let old = frecency_weight(5, now - 60 * 60 * 24 * 30, now);
        assert!(recent > old);
        assert_eq!(frecency_weight(0, now, now), 0);
    }
}
