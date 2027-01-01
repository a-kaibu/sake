//! IDirect3D8::CreateDevice と IDirect3DDevice8::Reset・CreateAdditionalSwapChain。
//!
//! 実機 (guest/d3d8init.golden・d3d8full.golden): 窓の装置は大きさ 0 を描く窓のクライアント領域にするが、書き戻すのは裏の面の数だけ。x87 の精度は
//! D3DCREATE_FPU_PRESERVE が無ければ単精度になり、装置を消しても戻らない。成功した Reset は裏の面と深度の面を作り直し、失敗すると成功するまで装置は
//! D3DERR_DEVICENOTRESET。

mod chain;
mod create;
mod reset;
#[cfg(test)]
pub(crate) mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_user32_core::windows::Windows;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Ask, Halt, Step};

use super::adapter::Tables;
use super::address::Word;
use super::cases::D3d8Case;
use super::chain::Chain;
use super::create::Storage;
use super::equipment::{Framed, Layout, layout};
use super::image::Shape;
use super::release::Full;
use super::settle::{Frame, PRESENT, Verdict, replaced_format, MODE_REFRESH};
use super::state::Values;
use super::switch::{ScreenCall, Switch};
use super::words::{read_words, write_words};
use crate::common::INVALIDCALL;
use crate::common::lives::Cleanup;
use crate::common::table::Table;

pub use self::chain::CreateSwapChain;
pub use self::create::CreateDevice;
pub use self::reset::Reset;

/// 語の並びでの、裏の面の数の位置。
const COUNT: u32 = 3;
/// 頼みの語の中の裏の面の形式の位置。
const FORMAT: u32 = 2;

/// 作る方法の借りる状態。
pub struct Framing<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// 全画面の装置の窓。
    pub full: &'a mut BTreeMap<u32, Full>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// アダプターの表。
    pub tables: &'a Tables,
    /// 今の画面の大きさ。
    pub screen: [u32; 2],
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 作る方法の頼み。答えは作った物の番地か、呼び出しの結果の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// user32 の入口を呼ぶ。答えは結果の一つ。
    Call(ScreenCall),
    /// 参照 1 の装置を作る。答えは番地の一つ。
    Device {
        /// 作る IDirect3D8。
        factory: u32,
        /// D3DDEVICE_CREATION_PARAMETERS の語。
        creation: [u32; 4],
    },
    /// 装置と共にある、参照 0 で留めが一つの面を順に作る。答えは番地。
    Surfaces {
        /// 装置。
        device: u32,
        /// 面の形と置き場。
        list: Vec<(Shape, Storage)>,
    },
    /// 参照 1 のスワップチェーンを作る。答えは番地の一つ。
    Chain {
        /// 装置。
        device: u32,
        /// 裏の面の並び。
        chain: Chain,
    },
    /// 呼んだスレッドの x87 の計算を単精度にする。
    SinglePrecision,
    /// 消えた物の領域と区画を返す。
    Reclaim(Cleanup<Va>),
}

impl Ask for Request {
    type Reply = Vec<u32>;
}

/// 切り替えと面の作成の後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Job {
    /// CreateDevice を終える。
    Create {
        /// IDirect3D8。
        factory: u32,
        /// D3DDEVICE_CREATION_PARAMETERS の語。
        creation: [u32; 4],
        /// 受けた頼み。
        frame: Frame,
        /// 頼みの番地。
        present: Va,
        /// 装置のポインタを書く番地。
        out: Va,
    },
    /// Reset を終える。
    Reset {
        /// 装置。
        device: u32,
        /// 受けた頼み。
        frame: Frame,
        /// 頼みの番地。
        present: Va,
    },
    /// Reset の、画面の設定を戻した後の拒み。
    Unreset {
        /// 装置。
        device: u32,
    },
    /// CreateDevice の、画面の設定を戻した後の拒み。
    Refused {
        /// 装置のポインタを書く番地。
        out: Va,
    },
}

/// 作りかけの装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Built {
    /// 装置。
    device: u32,
    /// 受けた頼み。
    frame: Frame,
    /// 頼みの番地。
    present: Va,
    /// CreateDevice の装置のポインタを書く番地。
    out: Option<Va>,
    /// 覆った窓があるか。
    covered: bool,
}

/// 作る方法の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 画面と窓の切り替えの呼び出しを待つ。
    Switching(Switch, Job),
    /// 装置を作るのを待つ。
    Opening(Job, Option<Full>),
    /// 前の面の物を返すのを待つ。残す値を持つ。
    Stripping(Built, Values),
    /// 面を作るのを待つ。
    Furnishing(Built, Values),
    /// x87 の精度を替えるのを待つ。
    Rounding(Built),
    /// 追加のスワップチェーンの面を作るのを待つ。
    Lining {
        /// 装置。
        device: u32,
        /// 受けた頼み。
        frame: Frame,
        /// 頼みの番地。
        present: Va,
        /// スワップチェーンのポインタを書く番地。
        out: Va,
    },
    /// スワップチェーンを作るのを待つ。
    Linking {
        /// 受けた頼み。
        frame: Frame,
        /// 頼みの番地。
        present: Va,
        /// スワップチェーンのポインタを書く番地。
        out: Va,
    },
}

/// 一手の結果。
type Stepped = Result<Step<Request, Next>, Halt>;

fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 答えの一つ目。
fn first(made: &[u32]) -> Result<u32, Halt> {
    made.first().copied().ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// 頼みの語を読む。
fn words(guest: &mut Guest<'_>, present: Va) -> Result<[u32; PRESENT], Halt> {
    read_words(guest, present)
}

/// D3DPRESENT_PARAMETERS `present` の裏の面の数を書く。
fn put_count(guest: &mut Guest<'_>, present: Va, count: u32) -> Result<(), Halt> {
    write_words(guest, Va::new(Word { base: present.get(), index: COUNT }.address()), &[count])
}

/// 置き換える形式 ([`replaced_format`]) があれば、拒む前に頼みの語へ書き戻す。
fn put_format(guest: &mut Guest<'_>, present: Va, words: [u32; PRESENT], verdict: Verdict) -> Result<(), Halt> {
    match (replaced_format(words), verdict) {
        (Some(format), Verdict::Accepted(_) | Verdict::Unmoded) => write_words(guest, Va::new(Word { base: present.get(), index: FORMAT }.address()), &[format]),
        _ => Ok(()),
    }
}

/// 裏の面の数 `count` を (あれば) 書き戻し、NULL を `out` へ書いて拒む。
fn refuse(guest: &mut Guest<'_>, count: Option<u32>, present: Va, out: Va) -> Result<(), Halt> {
    if let Some(count) = count {
        put_count(guest, present, count)?;
    }
    write_words(guest, out, &[0])
}

/// `frame` の面の並びと、描く窓。窓が 0 の頼みは `focus`。
fn surfaces(windows: &Windows, focus: u32, frame: Frame) -> Result<(Layout, u32), Halt> {
    let window = if frame.window == 0 { focus } else { frame.window };
    let found = windows.get(&Hwnd(window)).ok_or_else(|| refused(D3d8Case::WindowMissing))?;
    let (width, height) = found.client().size();
    let made = layout(frame, Size { width, height }).ok_or_else(|| refused(D3d8Case::WindowMissing))?;
    Ok((made, window))
}

/// 窓 `window` を覆うための値: 覆っている `previous` があれば戻すときの値を継ぐ。
fn covering(windows: &Windows, screen: [u32; 2], window: u32, previous: Option<Full>) -> Result<Full, Halt> {
    let ex_style = match previous.filter(|full| full.window == window) {
        Some(full) => full.ex_style,
        None => windows.get(&Hwnd(window)).ok_or_else(|| refused(D3d8Case::WindowMissing))?.ex_style,
    };
    let home = previous.map(|full| full.home).absent(Absent::Unset, screen);
    let presented = previous.is_some_and(|full| full.presented);
    Ok(Full { window, style: 0, ex_style, home, presented, refresh: MODE_REFRESH })
}

/// 装置 `built` の面を作る頼み。
fn furnishing<K: Framed>(state: &mut Framing<'_, K>, built: Built, kept: Values) -> Stepped {
    let focus = super::equipment::equipment(state.objects, built.device)?.creation[2];
    let (made, _) = surfaces(state.windows, focus, built.frame)?;
    Ok(Step::Ask(Request::Surfaces { device: built.device, list: made.surfaces }, Next::Furnishing(built, kept)))
}

/// 切り替えの次の呼び出し。残りが無ければ `job` をする。
fn switching<K: Framed>(state: Framing<'_, K>, mut switch: Switch, job: Job) -> Stepped {
    if let Some(call) = switch.call() {
        return Ok(Step::Ask(Request::Call(call), Next::Switching(switch, job)));
    }
    match job {
        Job::Create { factory, creation, .. } => Ok(Step::Ask(Request::Device { factory, creation }, Next::Opening(job, switch.covered()))),
        Job::Reset { device, frame, present } => reset::stripping(state, switch.covered(), Built { device, frame, present, out: None, covered: switch.covered().is_some() }),
        Job::Refused { out } => create::declined(state, out),
        Job::Unreset { device } => reset::unreset(state, device),
    }
}

/// 続き `next` を、頼みの答え `made` で進める。
fn advance<K: Framed>(mut state: Framing<'_, K>, next: Next, made: Vec<u32>) -> Stepped {
    match next {
        Next::Switching(mut switch, job) => {
            if let Some(&result) = made.first() {
                switch.returned(result);
            }
            switching(state, switch, job)
        }
        Next::Opening(job, cover) => create::opened(state, job, cover, first(&made)?),
        Next::Stripping(built, kept) => furnishing(&mut state, built, kept),
        Next::Furnishing(built, kept) => create::furnished(state, built, kept, &made),
        Next::Rounding(built) => create::finished(state, built),
        Next::Lining { device, frame, present, out } => chain::lined(state, (device, frame), (present, out), &made),
        Next::Linking { frame, present, out } => chain::linked(state, frame, (present, out), first(&made)?),
    }
}

const fn invalid() -> sake_winapi::step::Answer {
    sake_winapi::step::Answer::new(INVALIDCALL)
}
