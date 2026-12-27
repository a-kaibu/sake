//! USER の窓の値 (Get/SetWindowLong・Get/SetWindowWord) と CallWindowProc。
//!
//! 16 ビットの側は手続きを far の番地で持つ。自分の手続きの far の番地は 32 ビットの側の入口に、32 ビットの側の手続き
//! (システムのコントロールの手続きなど) はゲートのセグメントの中の入口にして渡す。

use sake_win16::far::FarPointer;
use sake_win16::longs::{self, Field, entry_index, entry_offset};
use sake_win16::message::Thin;

use super::cases::Win16Case;
use super::gate::{AfterFlat, Api16, Arg, Call, Call16, Entry, Flat, Handler16, Procedure, ProcedureKind, Reply16};
use super::message::{self, Widened};
use super::thunk::{Param, signed};
use crate::end::{End, Unsupported};
use crate::win::api::Dll::User32;
use crate::win::api::unsupported;
use crate::win::{Env, GateTarget, Windows, state};

/// 受け取った 32 ビットの手続きの入口を直に呼んだときの行 (引数は CallWindowProc から手続きを除いたもの)。
pub(super) static DIRECT: Api16 = Api16 { module: "USER", name: "CALLWINDOWPROC", params: &[Param::Handle, Param::Word, Param::Word, Param::Long], call: Call::Own(Handler16(call_window_proc)) };

impl Windows {
    /// 32 ビットの側の手続き `proc_addr` の、16 ビットの側へ渡す far の番地。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `End`
    /// - 後: 0 は 0、16 ビットの手続きの入口はその far の番地、他はゲートのセグメントの中の入口 (同じ手続きには同じ入口) @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, End>)]
    pub(super) fn far_procedure(&mut self, proc_addr: u32) -> Result<u32, End> {
        if proc_addr == 0 {
            return Ok(0);
        }
        if let Some(GateTarget::Procedure(procedure)) = self.target_at(proc_addr) {
            return Ok(procedure.far);
        }
        let system = self.win16.running_mut()?;
        let found = system.entries.iter().position(|entry| matches!(entry, Entry::Procedure32(at) if *at == proc_addr));
        let index = if let Some(index) = found {
            index
        } else {
            system.entries.push(Entry::Procedure32(proc_addr));
            system.entries.len().checked_sub(1).ok_or(state("入口の番目"))?
        };
        let offset = entry_offset(index).ok_or(End::Unsupported(Unsupported::TooManyImports))?;
        Ok(FarPointer { selector: system.gate.get(), offset }.to_u32())
    }

    /// 16 ビットの側の手続きの far の番地 `far` の、32 ビットの側の番地。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `End`
    /// - 後: 0 は 0、[`Windows::far_procedure`] の作った入口は元の手続き、他は 16 ビットの手続きを呼ぶ入口 @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, End>)]
    fn flat_procedure(&mut self, far: u32) -> Result<u32, End> {
        if far == 0 {
            return Ok(0);
        }
        let FarPointer { selector, offset } = FarPointer::from_u32(far);
        let system = self.win16.running()?;
        if selector == system.gate.get()
            && let Some(Entry::Procedure32(at)) = entry_index(offset).and_then(|index| system.entries.get(index))
        {
            return Ok(*at);
        }
        self.gate_address(GateTarget::Procedure(Procedure { kind: ProcedureKind::Window, far })).ok_or(state("手続きの入口"))
    }

    /// 32 ビットのウィンドウのモジュールの実体 `instance` の、16 ビットの実体。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `End`
    /// - 後: プログラムのモジュールはタスクの実体、他は 16 ビットの番号のハンドル @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, End>)]
    pub(super) fn narrow_instance(&mut self, instance: u32) -> Result<u32, End> {
        if instance == self.core.image_base {
            return Ok(u32::from(self.win16.running()?.instance));
        }
        Ok(u32::from(self.narrow_handle(instance)?))
    }
}

/// user32 の `name` を `args` で呼ぶ。
fn flat(name: &'static str, args: Vec<u32>, back: AfterFlat) -> Reply16 {
    Reply16::Flat(Flat { dll: User32, name, args: args.into_iter().map(Arg::Value).collect(), back, keep: Vec::new() })
}

/// 番号の引数の下の 16 ビット。
fn index_of(index: u32) -> Result<u16, End> {
    u16::try_from(index).map_err(|_| state("番号の引数"))
}

/// GetWindowLong。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: GetWindowLongA の値。手続きは far の番地にする @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn get_window_long(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index] = call.args[..] else { return Err(state("引数の数")) };
    let back = match longs::field(index_of(index)?) {
        Field::Procedure => AfterFlat::Procedure,
        Field::Instance => AfterFlat::Instance,
        Field::Parent => AfterFlat::Window,
        Field::Id | Field::Plain => AfterFlat::Plain,
    };
    Ok(flat("GetWindowLongA", vec![win.wide_handle(hwnd), signed(index)], back))
}

/// SetWindowLong。
///
/// # 契約
/// - 拒む: 引数の数が違うか、入口が尽きれば `End`
/// - 後: SetWindowLongA の前の値。手続きは far の番地と入口を替える @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn set_window_long(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index, value] = call.args[..] else { return Err(state("引数の数")) };
    let (value, back) = match longs::field(index_of(index)?) {
        Field::Procedure => (win.flat_procedure(value)?, AfterFlat::Procedure),
        Field::Instance | Field::Parent | Field::Id | Field::Plain => (value, AfterFlat::Plain),
    };
    Ok(flat("SetWindowLongA", vec![win.wide_handle(hwnd), signed(index), value], back))
}

/// GetWindowWord。実体・親・子の番号は 32 ビットでは LONG の欄なので、GetWindowLongA で読む。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: 欄の値の下の語。実体と親は 16 ビットのハンドル @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn get_window_word(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index] = call.args[..] else { return Err(state("引数の数")) };
    let (name, back) = match longs::field(index_of(index)?) {
        Field::Instance => ("GetWindowLongA", AfterFlat::Instance),
        Field::Parent => ("GetWindowLongA", AfterFlat::Window),
        Field::Id => ("GetWindowLongA", AfterFlat::Plain),
        Field::Procedure | Field::Plain => ("GetWindowWord", AfterFlat::Plain),
    };
    Ok(flat(name, vec![win.wide_handle(hwnd), signed(index)], back))
}

/// メッセージの引数と先の構造体を広げて、`head` に続けて渡す user32 の `name` の呼び出し。DefWindowProc と同じく、書かれた
/// 構造体は書き戻す。
///
/// # 契約
/// - 拒む: 表に無いメッセージか、読み書きできない番地なら `End`
/// - 後: `name` の呼び出し @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
/// - 失敗: 変えうる env — 途中で止まる
#[flux_rs::spec(fn(&Windows, &mut Env, &str, Vec<Arg>, [u32; 3]) -> Result<Flat, End>)]
pub(super) fn carried(win: &Windows, env: &mut Env<'_>, name: &'static str, head: Vec<Arg>, [number, word, far]: [u32; 3]) -> Result<Flat, End> {
    let half = |value: u32| u16::try_from(value).map_err(|_| state("16 ビットの引数"));
    let Widened { args: [message, wide, last], back } = message::widen_call(win, env, Thin { message: half(number)?, word: half(word)?, long: far })?;
    let mut args = head;
    args.extend([message, wide, last]);
    let (back, keep) = if back.is_some() { (AfterFlat::Defaulted, vec![number, word, far]) } else { (AfterFlat::Plain, Vec::new()) };
    Ok(Flat { dll: User32, name, args, back, keep })
}

/// CallWindowProc。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものか、入口が尽きれば `End`
/// - 後: 手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn call_window_proc(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [procedure, hwnd, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(win.flat_procedure(procedure)?), Arg::Value(win.wide_handle(hwnd))];
    Ok(Reply16::Flat(carried(win, env, "CallWindowProcA", head, [number, word, far])?))
}

/// 最初の引数のウィンドウへ、残りのメッセージと引数を渡す user32 の `name` の呼び出し。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものなら `End`
/// - 後: `name` の呼び出し @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&Windows, &mut Env, &Call16, &str) -> Result<Flat, End>)]
fn addressed(win: &Windows, env: &mut Env<'_>, call: &Call16, name: &'static str) -> Result<Flat, End> {
    let [hwnd, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    carried(win, env, name, vec![Arg::Value(win.wide_handle(hwnd))], [number, word, far])
}

/// SendMessage。
///
/// # 契約
/// - 拒む: [`addressed`] の拒むものなら `End`
/// - 後: 手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn send_message(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    Ok(Reply16::Flat(addressed(win, env, call, "SendMessageA")?))
}

/// SendDlgItemMessage。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものなら `End`
/// - 後: コントロールの手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn send_dlg_item_message(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [dialog, id, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(win.wide_handle(dialog)), Arg::Value(signed(id))];
    Ok(Reply16::Flat(carried(win, env, "SendDlgItemMessageA", head, [number, word, far])?))
}

/// PostMessage。積んだメッセージは呼び出しの後に取り出すので、呼び出しの間だけの写しが要る引数は渡せない。
///
/// # 契約
/// - 拒む: 引数の先の写しが要るメッセージか、[`addressed`] の拒むものなら `End`
/// - 後: PostMessageA の答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn post_message(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let flat = addressed(win, env, call, "PostMessageA")?;
    if flat.args.iter().any(|arg| !matches!(arg, Arg::Value(_))) {
        return Err(unsupported("PostMessage", Win16Case::MessageShape));
    }
    Ok(Reply16::Flat(flat))
}
