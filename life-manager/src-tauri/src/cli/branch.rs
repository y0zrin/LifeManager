//! 「作業をする」で作るブランチの名前（src/lib/branchName.ts と同じ決まり。#251）。
//! 画面とコマンドで違う名前になると、同じタスクのブランチが 2 つできるので、
//! 同じ題名の一覧（src/lib/branchName.cases.json）で両方をテストする

/// ブランチの名前の長さ（字の数）
const MAX_CHARS: usize = 40;

/// - にする字: git で使えない字・シェルや URL で困る字・日本語の括弧や句読点
const DASHED: &str = "~^:?*[]\\/'\"`<>|!$&;(){}#,@%=+「」『』（）［］【】〈〉《》、。・！？：；“”‘’…";

/// タスクの題名から、ブランチの名前を作る。作れないとき（題名が記号だけなど）は issue-12
pub fn branch_name_for(number: i64, title: &str) -> String {
    let nfkc = icu_normalizer::ComposingNormalizerBorrowed::new_nfkc().normalize(title);
    let mut s = String::new();
    for c in nfkc.chars() {
        let c = if c.is_whitespace() || c == '\u{feff}' || DASHED.contains(c) { '-' } else { c };
        // 続いた - と . は 1 つにする
        if (c == '-' || c == '.') && s.ends_with(c) {
            continue;
        }
        s.push(c);
    }
    let edge = |c: char| c == '-' || c == '.';
    let mut s = s.trim_matches(edge).to_string();
    if s.to_lowercase().ends_with(".lock") {
        s.truncate(s.len() - 5);
        s = s.trim_end_matches(edge).to_string();
    }
    if s.chars().count() > MAX_CHARS {
        s = s.chars().take(MAX_CHARS).collect::<String>().trim_end_matches(edge).to_string();
    }
    if s.is_empty() {
        format!("issue-{}", number)
    } else {
        s
    }
}

/// ブランチの名前の中の、タスクの番号（issue-12・feature/12-boss・12-fix など。src/lib/pulls.ts の issueOfBranch と同じ）
pub fn number_in(branch: &str) -> Option<i64> {
    let edge = |c: char| c == '/' || c == '_' || c == '-';
    let mut starts = vec![0];
    starts.extend(branch.char_indices().filter(|(_, c)| edge(*c)).map(|(i, _)| i + 1));
    for i in starts {
        let rest = &branch[i..];
        let word = rest.get(..5).filter(|w| w.eq_ignore_ascii_case("issue")).map(|_| rest[5..].strip_prefix(['-', '_']).unwrap_or(&rest[5..]));
        for r in [word, Some(rest)].into_iter().flatten() {
            let r = r.strip_prefix('#').unwrap_or(r);
            let digits = r.len() - r.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits > 0 && (digits == r.len() || r[digits..].starts_with(edge)) {
                return r[..digits].parse().ok();
            }
        }
    }
    None
}

/// git のブランチの名前として正しいか（コメントから読んだ名前に使う。WorkView の isBranchName と同じ）
pub fn is_branch_name(s: &str) -> bool {
    let bad = |c: char| c <= ' ' || c == '\x7f' || ":~^?*[\\".contains(c);
    !s.is_empty()
        && s.chars().count() <= 250
        && s != "@"
        && !s.starts_with(['-', '.'])
        && !s.ends_with(['/', '.'])
        && !s.ends_with(".lock")
        && !s.contains(bad)
        && !["..", "@{", "//", "/."].iter().any(|x| s.contains(x))
}

/// 止めた・引き継いだときのコメントから、続きのブランチを読む
pub fn continue_on(comment: &str) -> Option<&str> {
    let (_, rest) = comment.split_once("続きはブランチ「")?;
    let (name, after) = rest.split_once('」')?;
    (after.starts_with("にあります。") && is_branch_name(name)).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    // UT-152（1.1 単体テスト仕様書）: ブランチの名前が、画面と同じになる（同じ一覧を vitest でも見る。変更 23）
    #[test]
    fn names_branches_like_the_app() {
        let cases: Vec<(i64, String, String)> = serde_json::from_str(include_str!("../../../src/lib/branchName.cases.json")).unwrap();
        assert!(cases.len() > 10);
        for (number, title, name) in cases {
            assert_eq!(branch_name_for(number, &title), name, "{}", title);
        }
    }

    #[test]
    fn reads_the_number_in_a_branch_name() {
        let cases = [("issue-12", Some(12)), ("feature/12-boss", Some(12)), ("12-fix", Some(12)), ("Issue_7", Some(7)), ("fix/#3", Some(3)), ("main", None), ("v1.2", None), ("敵のAIを直す", None), ("4-55-git", Some(4))];
        for (name, number) in cases {
            assert_eq!(number_in(name), number, "{}", name);
        }
    }

    #[test]
    fn reads_the_branch_to_continue_on() {
        assert_eq!(continue_on("作業を止めました。続きはブランチ「敵を直す」にあります。"), Some("敵を直す"));
        assert_eq!(continue_on("@b さんに引き継ぎます。続きはブランチ「--upload-pack=x」にあります。"), None);
        assert_eq!(continue_on("続きはブランチ「a:main」にあります。"), None);
        assert_eq!(continue_on("続きはブランチ「a」です"), None);
    }
}
