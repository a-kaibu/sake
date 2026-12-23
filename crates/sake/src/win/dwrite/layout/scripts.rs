//! 文字の用字系 (Unicode の Script)。Windows 実機 (guest/dwcluster.golden) では、結合する記号でも、前の字と用字系が違えば別のまとまりになる。

/// 用字系の表の、番号のビットの数。上に範囲の初めの文字が入る (build/scripts.rs と同じ)。
const SCRIPT_BITS: u32 = 8;

/// 文字の範囲の用字系の表 (build/scripts.rs が作る 4 バイトずつの語)。
static SCRIPTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dwscripts.bin"));

/// 一つに決まる用字系。値は表の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Script(pub(super) u32);

/// 文字 `point` の用字系。
///
/// # 契約
/// - 拒む: どの用字系とも使う文字と、前の文字に従う文字と、表に無い文字は `None`
/// - 後: 同じ用字系の文字どうしは等しい @test(scripts_come_from_the_table) @test(sake::guests dwcluster::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<Script>)]
pub(super) fn script_of(point: u32) -> Option<Script> {
    let (words, _) = SCRIPTS.as_chunks::<4>();
    let after = words.partition_point(|word| u32::from_le_bytes(*word) >> SCRIPT_BITS <= point);
    let number = u32::from_le_bytes(*words.get(after.checked_sub(1)?)?) & !(u32::MAX << SCRIPT_BITS);
    (number != 0).then_some(Script(number))
}

/// 用字系 `own` の文字が、用字系 `run` の並びに続かずに新しい並びを始めるか。
///
/// # 契約
/// - 後: 両方が決まっていて違うときだけ真 @kani(dwrite_scripts_part)
///
/// 篩型で絞らない: 用字系はどの組でも (比べるだけ)
#[flux_rs::spec(fn(Option<Script>, Option<Script>) -> bool)]
pub(super) const fn parted(run: Option<Script>, own: Option<Script>) -> bool {
    match (run, own) {
        (Some(run), Some(own)) => run.0 != own.0,
        (None, _) | (_, None) => false,
    }
}
