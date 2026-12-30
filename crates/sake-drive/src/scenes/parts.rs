//! 台本の一手と、待つ画面の読み方。

use super::*;

/// 入れる操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    /// ウィンドウの中の位置を左のボタンで押して離す。
    Click { x: i32, y: i32 },
    /// キーを押して離す。
    Key { vk: Vk, scan: Scan },
    /// 最小化したウィンドウを利用者が元に戻す ([`InputEvent::Restore`])。
    Restore,
}

/// 着く画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Goal {
    pub(super) name: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) cells: Grid,
    pub(super) still: Duration,
    pub(super) within: Duration,
    /// 着くまで繰り返す操作とその間隔。
    pub(super) every: Option<(Duration, Act)>,
}

/// 台本の一手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Wait(Duration),
    Act(Act),
    Arrive(Goal),
}

/// 始めた一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Begun {
    pub(super) at: Instant,
    /// 次に操作を繰り返す時刻。
    pub(super) press: Option<Instant>,
    /// 記録と同じ画面のウィンドウと、同じになった時刻。
    pub(super) held: Option<(u32, Instant)>,
    /// 次に画面を記録と比べてよい時刻。
    pub(super) look: Instant,
}

/// 着いた画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// 台本の画面の名前。
    pub name: String,
    /// 着いたと決めた時刻。
    pub at: Instant,
    /// 着いた画面。
    pub frame: Frame,
}

/// 台本の駆動の今。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stand {
    /// 一手を待っている (その一手の説明)。
    Waiting(String),
    /// 期限までに一手が終わらなかった (その一手の説明)。
    Late(String),
    /// 全ての手が終わった。
    Done,
}

/// 長さ `count` ミリ秒。
///
/// # 契約
/// - 後: `count` ミリ秒の長さ (u64 のナノ秒の上限で止まる) @test(a_program_plays_to_its_end)
pub(super) const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

/// 語を一つ読む。
///
/// # 契約
/// - 拒む: 語が無いか、`T` の値でなければ理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 次の語の値 @test(a_program_plays_to_its_end)
/// - 失敗: 変えうる words — 読めない語も取る
pub(super) fn word<'w, T: std::str::FromStr>(words: &mut impl Iterator<Item = &'w str>) -> Result<T, String> {
    let text = words.next().ok_or("語が足りない")?;
    text.parse().map_err(|_| format!("読めない値: {text}"))
}

/// 操作を読む。
///
/// # 契約
/// - 拒む: 操作の形でなければ理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 読んだ操作 @test(a_program_plays_to_its_end)
/// - 失敗: 変えうる words — 読めない語も取る
pub(super) fn act<'w>(words: &mut impl Iterator<Item = &'w str>) -> Result<Act, String> {
    match words.next() {
        Some("click") => Ok(Act::Click { x: word(words)?, y: word(words)? }),
        Some("key") => Ok(Act::Key { vk: Vk(word(words)?), scan: Scan { code: word(words)?, extended: false } }),
        Some("restore") => Ok(Act::Restore),
        other => Err(format!("操作でない: {}", other.absent_default(Absent::Omitted))),
    }
}

/// 大きさ `<幅>x<高さ>` を読む。
///
/// # 契約
/// - 拒む: 大きさの形でなければ理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 幅と高さ @test(a_program_plays_to_its_end)
/// - 失敗: 変えうる words — 読めない語も取る
pub(super) fn size<'w>(words: &mut impl Iterator<Item = &'w str>) -> Result<(u32, u32), String> {
    let size: String = word(words)?;
    let (width, height) = size.split_once('x').ok_or("大きさでない")?;
    Ok((word(&mut std::iter::once(width))?, word(&mut std::iter::once(height))?))
}

/// 着く画面を読む (繰り返す操作は除く)。
///
/// # 契約
/// - 拒む: 形が違うか、升の色の数が違えば理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 読んだ画面 @test(a_program_plays_to_its_end)
/// - 失敗: 変えうる words — 読めない語も取る
pub(super) fn goal<'w>(words: &mut impl Iterator<Item = &'w str>) -> Result<Goal, String> {
    let name = word(words)?;
    let (width, height) = size(words)?;
    let (still, within) = (millis(word(words)?), millis(word(words)?));
    let hex: String = word(words)?;
    let cells = Grid::read(&hex)?;
    Ok(Goal { name, width, height, cells, still, within, every: None })
}

/// 画面の升の色。
pub(super) fn cells(frame: &Frame) -> Option<Grid> {
    Grid::of(Size { width: frame.width, height: frame.height }, &frame.shown.pixels())
}
