//! 帯の作成、帯の追加、帯への問い合わせ。

use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Next, Procedure, Rebars, Request, ask, done, held, message, walk};
use super::super::{Band, Placed, Rebar, information, rows, tall};

/// REBARINFO の大きさ。
const BAR_INFO: u32 = 12;
/// REBARBANDINFOW の大きさ (記録した形)。
const BAND_INFO: u32 = 0x50;
/// RBBIM_STYLE | RBBIM_CHILD | RBBIM_CHILDSIZE | RBBIM_SIZE。
const INSERTED: u32 = 0x71;
/// 上と RBBIM_HEADERSIZE。
const ASKED: u32 = 0x871;
/// RBBS_NOGRIPPER。
const NO_GRIPPER: u32 = 0x100;

/// RB_SETBARINFO。
///
/// # 契約
/// - 拒む: 状態の無い帯、大きさ 12・fMask 0 の他の REBARINFO
/// - 失敗: 読めない番地
/// - 後: TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn set_information(state: &mut Rebars<'_>, hwnd: Hwnd, info: u32) -> Procedure {
    held(state.bars, hwnd)?;
    let [size, mask, _] = state.guest.words::<3>(Va::new(info))?;
    if size != BAR_INFO || mask != 0 {
        return Err(message());
    }
    done(1)
}

/// RB_INSERTBANDW: `index` は -1 (終わりに足す) だけ。子の親を尋ねる。
///
/// # 契約
/// - 拒む: 状態の無い帯、記録した形でない REBARBANDINFOW
/// - 失敗: 読めない番地
/// - 後: 子の親の問い @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
pub(super) fn insert(state: &mut Rebars<'_>, hwnd: Hwnd, index: u32, info: u32) -> Procedure {
    held(state.bars, hwnd)?;
    let [size, mask, style, _, _, _, _, _, child, width, height, wanted] = state.guest.words::<12>(Va::new(info))?;
    let (width, wanted) = (width.cast_signed(), wanted.cast_signed());
    // 欲しい幅の帯の後ろに足した帯は測っていない。
    if index != u32::MAX || size != BAND_INFO || mask != INSERTED || style != NO_GRIPPER || wanted < width || held(state.bars, hwnd)?.wanting() {
        return Err(message());
    }
    let band = Band { child, style, width, wanted, height: height.cast_signed() };
    ask(Request::Parent(Hwnd(child)), Next::Parented(hwnd, band))
}

/// 子の親が分かった。帯の子でないウィンドウは帯へ付け替える。
///
/// # 契約
/// - 拒む: 子でないウィンドウ
/// - 後: 親が帯なら帯を足し、他は ComboBoxEx32 かを尋ねる @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn parented(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd, band: Band, parent: Option<Hwnd>) -> Procedure {
    let parent = parent.ok_or_else(message)?;
    // 付け替えの知らせを測ったのは comctl32 の ComboBoxEx32 だけ。
    if parent != hwnd {
        return ask(Request::ComboBox(Hwnd(band.child)), Next::Checked(hwnd, band));
    }
    added(bars, hwnd, band)
}

/// 帯を足して並べ直し、TRUE。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 帯の様子の問い @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn added(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd, band: Band) -> Procedure {
    held(bars, hwnd)?.bands.push(band);
    walk::arrange(hwnd, false, 1)
}

/// RB_GETBANDINFOW。
///
/// # 契約
/// - 拒む: 無い帯、記録した形でない REBARBANDINFOW、書けない番地
/// - 後: 欄を書いて TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn band(state: &mut Rebars<'_>, hwnd: Hwnd, index: u32, out: u32) -> Procedure {
    let found = held(state.bars, hwnd)?.bands.get(host_len(index)).copied().ok_or_else(message)?;
    let [size, mask] = state.guest.words::<2>(Va::new(out))?;
    if size != BAND_INFO || mask != ASKED {
        return Err(message());
    }
    for (at, value) in information(&found, out) {
        state.guest.write(Va::new(at), &value.to_le_bytes()).map_err(|_| message())?;
    }
    done(1)
}

/// 今の置き方。
fn placed(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd) -> Result<Vec<Placed>, Halt> {
    let bar = held(bars, hwnd)?;
    Ok(bar.place(bar.laid))
}

/// 帯の数を数にする。
fn count(of: usize) -> Procedure {
    done(u32::try_from(of).map_err(|_| message())?)
}

/// RB_GETRECT: `index` 番目の帯の長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 無い帯か書けない番地
/// - 後: 長方形を書いて TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn rectangle(state: &mut Rebars<'_>, hwnd: Hwnd, index: u32, out: u32) -> Procedure {
    let found = placed(state.bars, hwnd)?.get(host_len(index)).ok_or_else(message)?.band;
    let bytes = [found.left, found.top, found.right, found.bottom].map(|value| value.cast_unsigned().to_le_bytes()).concat();
    state.guest.write(Va::new(out), &bytes).map_err(|_| message())?;
    done(1)
}

/// RB_GETBANDCOUNT・RB_GETROWCOUNT・RB_GETROWHEIGHT・RB_GETBARHEIGHT。
///
/// # 契約
/// - 拒む: 状態の無い帯、無い帯の行の高さ
/// - 後: 帯の数、行の数、帯の行の高さ、帯の高さ @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn measure(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd, asked: Measure) -> Procedure {
    match asked {
        Measure::Bands => count(held(bars, hwnd)?.bands.len()),
        Measure::Rows => count(rows(&placed(bars, hwnd)?)),
        Measure::RowHeight(index) => {
            let found = placed(bars, hwnd)?.get(host_len(index)).ok_or_else(message)?.band;
            done(tall(found).cast_unsigned())
        }
        Measure::BarHeight => done(held(bars, hwnd)?.height.cast_unsigned()),
    }
}

/// [`measure`] で尋ねるもの。
#[derive(Clone, Copy)]
pub(super) enum Measure {
    Bands,
    Rows,
    RowHeight(u32),
    BarHeight,
}
