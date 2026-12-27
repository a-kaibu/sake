//! ディレクトリの名前を UTF-16 で書く関数 (kernel32 の `GetCurrentDirectoryW`・`GetTempPathW`)。
//!
//! `GetCurrentDirectoryW` の規則は ANSI の関数と同じで、大きさと長さを単位で数える (guest/wideenv.golden の dir.*)。
//! `GetTempPathW` は入れ物の全体を書く (guest/temppathw.golden): 名前の後ろを 0 で埋め、収まらなければ全てを 0 にするか、
//! 終わりの区切りだけが収まらない名前を区切り無しで書く ([`temp_answer`])。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::path::BACKSLASH;
use crate::path::{current_units, terminated};
use sake::win::{Reply, state};
use crate::folders::{Out, TempName, temp_name, write_name};

/// GetTempPathW が一度に書くバイト数 (環境変数の名前の上限 32767 単位より長い)。
const ZEROED: usize = 0x1_0000;

/// 名前を UTF-16 で書く関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetCurrentDirectoryW", portable get_current_directory_w),
    api!(Kernel32, "GetTempPathW", portable get_temp_path_w),
];

/// 現在のディレクトリの名前を読む。
///
/// # 契約
/// - 拒む: [`write_name`] の拒むもの
/// - 後: [`write_name`] で現在のディレクトリの名前を書く @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, Va)) -> Result<Reply, End>)]
fn get_current_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (size, buffer): (DataLength, Va)) -> Result<Reply, End> {
    let name = current_units(&ctx.dll().current_dir);
    write_name(ctx, "GetCurrentDirectoryW", Out { buffer: buffer.get(), size: size.0 }, name.len(), &terminated(&name))
}

/// 名前の長さと、`\\` で終わるか。
#[derive(Clone, Copy)]
struct Shape {
    /// 単位の数。
    len: u32,
    /// `\\` で終わる。
    closed: bool,
}

impl Shape {
    /// 名前 `units` の形。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットを超えれば `End`
    /// - 後: 単位の数と、最後の単位が `\\` か @test(sake::guests temppathw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (数えるだけ)
    fn of(units: &[u16]) -> Result<Shape, End> {
        Ok(Shape { len: u32::try_from(units.len()).map_err(|_| state("一時のディレクトリの名前の長さ"))?, closed: units.last() == Some(&BACKSLASH) })
    }

    /// 終わりの区切りを足した長さ。
    ///
    /// # 契約
    /// - 後: 区切りで終わればその長さ、他は 1 を足した長さ @kani(temp_path_answers)
    ///
    /// 篩型で絞らない: 形はどの値でも (足すだけ)
    const fn ended(self) -> u32 {
        if self.closed { self.len } else { self.len.saturating_add(1) }
    }
}

/// GetTempPathW が入れ物に書くもの (後ろは全て 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TempText {
    /// 区切りで終わる名前。
    Ended,
    /// 終わりの区切りを足していない完全な名前。
    Bare,
    /// 何も (全て 0)。
    Zeros,
}

/// 値の形が `raw`、完全な名前の形が `full` のとき、大きさ `size` 単位の入れ物に書くものと返す値。
///
/// # 契約
/// - 拒む: 値は収まるが完全な名前が収まらなければ `None` (値より長くなる相対の名前。測っていない)
/// - 後: 値が終わりの 0 と一緒に収まらなければ全て 0 と、値に区切りを足して 0 を含めた長さ。収まれば、区切りで終わる名前も収まるなら書いてその長さ、完全な名前だけが収まるならそれと、区切りと 0 を含めた長さ @kani(temp_path_answers) @test(sake::guests temppathw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
const fn temp_answer(raw: Shape, full: Shape, size: u32) -> Option<(TempText, u32)> {
    if raw.len >= size {
        return Some((TempText::Zeros, raw.ended().saturating_add(1)));
    }
    if full.ended() < size {
        Some((TempText::Ended, full.ended()))
    } else if full.len < size {
        Some((TempText::Bare, full.ended().saturating_add(1)))
    } else {
        None
    }
}

/// 一時のディレクトリの名前。
///
/// # 契約
/// - 拒む: [`temp_name`] の拒むもの。NULL の入れ物と 0 でない大きさ、[`temp_answer`] の測っていない形は `Unsupported`。書けなければ例外
/// - 後: [`temp_answer`] の名前を書き、入れ物の残りを 0 で埋める。最後のエラーは変えない @test(sake::guests temppathw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, Va)) -> Result<Reply, End>)]
fn get_temp_path_w(ctx: &mut Ctx<'_, '_, Kernel32>, (size, buffer): (DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetTempPathW";
    if buffer.get() == 0 && size.0 != 0 {
        return Err(unsupported(API, Kernel32Case::NullBufferNonzeroSize));
    }
    let TempName { raw, mut full } = temp_name(ctx, API)?;
    let (text, returned) = temp_answer(Shape::of(&raw)?, Shape::of(&full)?, size.0).ok_or(unsupported(API, Kernel32Case::TempPathGrows))?;
    match text {
        TempText::Zeros => full.clear(),
        TempText::Ended if full.last() != Some(&BACKSLASH) => full.push(BACKSLASH),
        TempText::Ended | TempText::Bare => {}
    }
    if size.0 != 0 {
        let mut bytes: Vec<u8> = full.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        // 名前の後の 0 は区切って書く: 大きさはゲストの渡す値で、メモリの終わりより先まで求められても、書けない所で止まる。
        let whole = sake::guest::host_len(size.0).saturating_mul(2);
        bytes.resize(whole.min(ZEROED), 0);
        let mut written = 0_usize;
        while written < whole {
            let at = u32::try_from(written).ok().and_then(|written| buffer.get().checked_add(written)).ok_or(state("書ける所の終わり"))?;
            if let Err(reply) = ctx.write_or_raise(Va::new(at), &bytes)? {
                return Ok(reply);
            }
            written = written.saturating_add(bytes.len());
            bytes = vec![0; whole.saturating_sub(written).min(ZEROED)];
        }
    }
    Ok(Reply::Return(returned))
}
