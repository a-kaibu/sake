//! ウィンドウの手続きの重ね掛け (`SetWindowSubclass`・`GetWindowSubclass`・`RemoveWindowSubclass`・`DefSubclassProc`)。
//!
//! 最初に足すとウィンドウの手続きを自分の入口 ([`subclass_proc`]) に差し替え、元の手続きを覚える。メッセージが来ると、新しく足した
//! 手続きから順に `DefSubclassProc` で呼び、終わりに元の手続きを呼ぶ (Windows 実機 guest/subclass.golden)。全て外すと元の手続きに戻し、
//! WM_NCDESTROY が元の手続きから戻ると記録を捨てる。
//!
//! x64 のプロセスの手続きは LPARAM の指す構造体を x64 の形で読むので、形が幅で変わるメッセージは中身を置き直して呼び、戻ったら写す。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Param, Wparam};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::{Reply, leaf};
use sake_comctl32_core::subclass::{Chain, Key};
use sake_save::Save;
use sake_win64::message::{self, Sent};

use crate::{Comctl32, Next};

/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x82;

/// 重ね掛けの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "DefSubclassProc", def_subclass_proc),
    api!(Comctl32, "GetWindowSubclass", get_window_subclass),
    api!(Comctl32, "RemoveWindowSubclass", remove_window_subclass),
    api!(Comctl32, "SetWindowSubclass", set_window_subclass),
];

/// 重ね掛けしたウィンドウの手続きの入口。
pub static ENTRY: Api = api!(Comctl32, "SubclassProc", subclass_proc);

/// 手続きを重ねたウィンドウ。
#[derive(Debug, Save)]
pub struct Subclassed {
    /// 元の手続き。
    #[save(1)]
    old: u32,
    /// 重ねた手続き。
    #[save(2)]
    chain: Chain,
    /// 呼んでいる途中の手続きの番号 (内側が後ろ)。
    #[save(3)]
    running: Vec<u32>,
}

/// 呼んだ手続きの後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub struct Returning {
    /// ウィンドウ。
    #[save(1)]
    hwnd: Hwnd,
    /// この呼び出し。
    #[save(2)]
    step: Step,
    /// 中身を置き直した LPARAM の番地。
    #[save(3)]
    copied: Option<u32>,
}

/// 呼び出しがどこから来てどこへ行くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 届いたメッセージを最初の手続きへ渡した。`bool` は WM_NCDESTROY か。
    #[save(1)]
    Arrived(#[save(1)] bool),
    /// `DefSubclassProc` が次の手続きへ渡した。
    #[save(2)]
    Passed,
}

/// メッセージ一つ。
#[derive(Clone, Copy)]
struct Delivery {
    hwnd: Hwnd,
    message: u32,
    wparam: u32,
    lparam: u32,
}

/// `delivery` を、番号 `after` の手続きの次 (`None` は最初) へ渡す。重ねたものが尽きれば元の手続き。
///
/// # 契約
/// - 拒む: 重ねた記録が無ければ内部の不変条件の違反、中身の形の分かる LPARAM を読めなければ例外の答え
/// - 後: 次の手続きを呼ぶ答え @test(sake::guests subclass::the_default_host_matches_windows) @test(sake::guests x64subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んでいる番号を積んだ後で止まる
fn deliver(ctx: &mut Ctx<'_, '_, Comctl32>, delivery: Delivery, after: Option<u32>, step: Step) -> Result<Reply, End> {
    let Delivery { hwnd, message, wparam, lparam } = delivery;
    let wide = ctx.view().is_wide();
    let mut copied = None;
    let mut last = Arg::Value(lparam);
    if wide
        && lparam != 0
        && let message::Lparam::Pointed(kind) = message::lparam(Sent { message, wparam })
        && let Some((narrow, far)) = kind.sizes()
        && narrow != far
    {
        match abi::read_vec(ctx.process(), ctx.env(), Va::new(lparam), narrow).or_fault()? {
            Ok(bytes) => {
                last = Arg::Block(bytes);
                copied = Some(lparam);
            }
            Err(fault) => return Ok(Reply::Raise(sake::win::access_violation(ctx.at().eip, fault))),
        }
    }
    let record = ctx.dll_mut().subclassed.get_mut(&hwnd).ok_or(sake::win::state("手続きを重ねた記録が無い"))?;
    let mut args = vec![Arg::Value(hwnd.0), Arg::Value(message), Arg::Value(wparam), last];
    let target = if let Some(link) = record.chain.older(after) {
        args.extend([Arg::Value(link.id), Arg::Value(link.data)]);
        record.running.push(link.serial);
        link.proc
    } else {
        record.running.push(0);
        record.old
    };
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Subclass(Returning { hwnd, step, copied })) }))
}

/// 呼んだ手続きが答え `result` で戻った。
///
/// # 契約
/// - 拒む: 置き直した中身が無ければ内部の不変条件の違反
/// - 後: 中身を写し戻して `result` を返す。WM_NCDESTROY なら記録を捨て、全て外れていれば元の手続きに戻す @test(sake::guests subclass::the_default_host_matches_windows) @test(sake::guests x64subclass::the_default_host_matches_windows)
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Comctl32>, returning: Returning, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let Returning { hwnd, step, copied } = returning;
    if let Some(record) = ctx.dll_mut().subclassed.get_mut(&hwnd) {
        record.running.pop();
    }
    match step {
        Step::Arrived(true) => {
            ctx.dll_mut().subclassed.remove(&hwnd);
        }
        Step::Arrived(false) | Step::Passed => release(ctx, hwnd)?,
    }
    if let Some(at) = copied {
        let bytes = contents.first().ok_or(sake::win::state("置き直した LPARAM の中身"))?;
        if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), bytes).or_fault()? {
            return Ok(Reply::Raise(sake::win::access_violation(ctx.at().eip, fault)));
        }
    }
    Ok(Reply::Return(result))
}

/// 全て外れて呼んでいる途中でもなければ、元の手続きに戻して記録を捨てる。後から手続きを差し替えられていれば、記録を残して
/// 元の手続きへ渡し続ける。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: 上の通り @test(sake::guests subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
fn release(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Result<(), End> {
    let Some(old) = ctx.dll().subclassed.get(&hwnd).filter(|record| record.chain.is_empty() && record.running.is_empty()).map(|record| record.old) else { return Ok(()) };
    if super::needs::restore(ctx, hwnd, ENTRY.name, old)? {
        ctx.dll_mut().subclassed.remove(&hwnd);
    }
    Ok(())
}

/// # 契約
/// - 拒む: [`deliver`] の拒むもの
/// - 後: 重ねた手続きを新しい順に呼ぶ @test(sake::guests subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`deliver`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn subclass_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    super::needs::procedure_called(ctx);
    let delivery = Delivery { hwnd, message: message.0, wparam: wparam.0, lparam: lparam.0 };
    deliver(ctx, delivery, None, Step::Arrived(message.0 == WM_NCDESTROY))
}

/// `DefSubclassProc(ウィンドウ, メッセージ, WPARAM, LPARAM)`。
///
/// # 契約
/// - 拒む: [`deliver`] の拒むもの
/// - 後: 呼んでいる手続きの次へ渡す。手続きの外なら元の手続きへ渡し、手続きを重ねていないウィンドウは 0 @test(sake::guests subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`deliver`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn def_subclass_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let Some(record) = ctx.dll().subclassed.get(&hwnd) else { return Ok(Reply::Return(0)) };
    // 手続きの外は、どの手続きより前に足した番号 (0) の次、つまり元の手続き。
    let after = match record.running.last() {
        Some(serial) => *serial,
        None => 0,
    };
    let delivery = Delivery { hwnd, message: message.0, wparam: wparam.0, lparam: lparam.0 };
    deliver(ctx, delivery, Some(after), Step::Passed)
}

/// `SetWindowSubclass(ウィンドウ, 手続き, 番号, 値)`。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: NULL の手続き、無いウィンドウ、他のスレッドのウィンドウは FALSE。他は手続きを足して (同じ手続きと番号なら値を替えて) TRUE。最後のエラーは変えない @test(sake::guests subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 手続きを差し替えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, Va, Param, Param)) -> Result<Reply, End>)]
fn set_window_subclass(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, proc, id, data): (Hwnd, Va, Param, Param)) -> Result<Reply, End> {
    if proc.get() == 0 || !super::needs::own_window(ctx, hwnd) {
        return Ok(Reply::Return(FALSE));
    }
    if !ctx.dll().subclassed.contains_key(&hwnd)
        && let Some(old) = super::needs::replace_proc(ctx, hwnd, ENTRY.name)?
    {
        ctx.dll_mut().subclassed.insert(hwnd, Subclassed { old, chain: Chain::default(), running: Vec::new() });
    }
    let record = ctx.dll_mut().subclassed.get_mut(&hwnd).ok_or(sake::win::state("手続きを重ねた記録が無い"))?;
    record.chain.set(Key { proc: proc.get(), id: id.0 }, data.0);
    Ok(Reply::Return(TRUE))
}

/// `GetWindowSubclass(ウィンドウ, 手続き, 番号, 値の受け取り先)`。
///
/// # 契約
/// - 後: 重ねてあれば値を書いて TRUE、無ければ 0 を書いて FALSE。受け取り先が NULL なら書かない @test(sake::guests subclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, Va, Param, Va)) -> Result<Reply, End>)]
fn get_window_subclass(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, proc, id, out): (Hwnd, Va, Param, Va)) -> Result<Reply, End> {
    let found = ctx.dll().subclassed.get(&hwnd).and_then(|record| record.chain.data(Key { proc: proc.get(), id: id.0 }));
    let (data, answer) = match found {
        Some(data) => (data, TRUE),
        None => (0, FALSE),
    };
    if out.get() != 0 && let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), out, &data.to_le_bytes()).or_fault()? {
        return Ok(Reply::Raise(sake::win::access_violation(ctx.at().eip, fault)));
    }
    Ok(Reply::Return(answer))
}

/// `RemoveWindowSubclass(ウィンドウ, 手続き, 番号)`。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: 重ねてあれば外して TRUE、無ければ FALSE。最後のエラーは変えない @test(sake::guests subclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`release`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, Va, Param)) -> Result<Reply, End>)]
fn remove_window_subclass(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, proc, id): (Hwnd, Va, Param)) -> Result<Reply, End> {
    let removed = ctx.dll_mut().subclassed.get_mut(&hwnd).is_some_and(|record| record.chain.remove(Key { proc: proc.get(), id: id.0 }));
    release(ctx, hwnd)?;
    Ok(Reply::Return(if removed { TRUE } else { FALSE }))
}
