//! 測った文字列を描くときの、部分のまとめ方。
//!
//! 答えは Windows 実機 (guest/uspjoin.golden・uspgroup*.golden) で測った。

/// 種類 `script` の部分を、隣の部分と一度に描くために、書体の字形の置き換え表 (GSUB) に要る札。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    /// どの書体でも一度に描く (空白・制御文字・書体によらない記号)。
    Always,
    /// この札が要る。
    Tag(u32),
    /// 札によらず別に描く (書体に無い数字の種類 0)。
    Never,
}

/// 種類 `script` の部分を隣の部分と一度に描く条件。
///
/// # 契約
/// - 後: 測った文字の種類ごとの札 @kani(usp10_joints_follow_the_letters) @test(sake::guests uspjoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (測った種類の他は書体に無い数字と同じ)
#[must_use]
#[flux_rs::spec(fn(u16) -> Joint)]
pub const fn joint(script: u16) -> Joint {
    match script {
        1 | 23 | 88 | 195 => Joint::Always,
        2..=6 => Joint::Tag(u32::from_be_bytes(*b"latn")),
        7 => Joint::Tag(u32::from_be_bytes(*b"grek")),
        8 => Joint::Tag(u32::from_be_bytes(*b"cyrl")),
        14 => Joint::Tag(u32::from_be_bytes(*b"kana")),
        17 | 22 => Joint::Tag(u32::from_be_bytes(*b"hani")),
        _ => Joint::Never,
    }
}

/// 部分のグリフ `parts` (種類の番号とグリフ) を、一度に描く並びごとに分ける。`tags` は書体の GSUB の札で、札を見ない書体は `None`。
///
/// # 契約
/// - 後: 隣り合う、札の条件 ([`joint`]) を満たす部分は一つに、他の部分は一つずつ。部分が無ければ空の並びが一つ @test(only_joined_neighbours_share_a_line) @test(joined_lines_keep_every_glyph_in_order)
///
/// 篩型で絞らない: 部分はどの並びでも (分けるだけ)
#[must_use]
pub fn lines_of<'a>(parts: impl IntoIterator<Item = (u16, &'a [u16])>, tags: Option<&[u32]>) -> Vec<Vec<u16>> {
    let joins = |script: u16| match (tags, joint(script)) {
        (None, _) | (Some(_), Joint::Always) => true,
        (Some(tags), Joint::Tag(tag)) => tags.contains(&tag),
        (Some(_), Joint::Never) => false,
    };
    let mut lines: Vec<Vec<u16>> = Vec::new();
    let mut line: Vec<u16> = Vec::new();
    let mut open = false;
    for (script, glyphs) in parts {
        let joined = joins(script);
        if (!open || !joined) && !line.is_empty() {
            lines.push(core::mem::take(&mut line));
        }
        line.extend_from_slice(glyphs);
        open = joined;
    }
    lines.push(line);
    lines
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
