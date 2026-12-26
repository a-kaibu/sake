//! 全画面の装置の画面と窓の切り替え。user32 の入口を順に呼び、戻ったら装置を作るか作り直す。
//!
//! Windows 実機 (guest/d3d8full.golden) の順: 全画面にするときは画面の大きさを替えてから窓を覆い、戻すときは窓の様式を戻してから
//! 画面の大きさを戻す。全画面から全画面へは、様式を戻して、画面の大きさを替えて、覆い直す。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::end::End;
use sake::win::api::{Dll, unsupported};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{self, Continues};
use sake::win::Reply;

use super::adapter::DISPLAY_MODE;
use super::cases::D3d8Case;
use super::chain::put_count;
use super::device::{Device, equip};
use super::image::put_words;
use super::object::{Kind, new_object};
use super::reset::strip;
use super::settle::Frame;
use super::state::Values;
use super::{D3D_OK, D3d8, INVALIDCALL};

/// 全画面の装置の覆っている窓と、戻すときの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Full {
    /// 覆っている窓。
    #[save(1)]
    pub(super) window: u32,
    /// 覆う前の様式。
    #[save(2)]
    style: u32,
    /// 覆う前の拡張の様式。
    #[save(3)]
    ex_style: u32,
    /// 全画面にする前の画面の大きさ。
    #[save(4)]
    home: [u32; 2],
    /// 全画面で Present したか。Present した装置の Release は、窓を戻す前に最後のエラーを 0 にする (guest/d3d8full.golden)。
    #[save(5)]
    pub(super) presented: bool,
}

/// 画面と窓の切り替えの後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Finish {
    /// CreateDevice を終える。
    #[save(1)]
    Create {
        /// IDirect3D8。
        #[save(1)]
        factory: u32,
        /// D3DDEVICE_CREATION_PARAMETERS の語。
        #[save(2)]
        creation: [u32; 4],
        /// 受けた頼み。
        #[save(3)]
        frame: Frame,
        /// 頼みの番地。
        #[save(4)]
        present: u32,
        /// 装置のポインタを書く番地。
        #[save(5)]
        out: u32,
    },
    /// Reset を終える。
    #[save(2)]
    Reset {
        /// 装置。
        #[save(1)]
        device: u32,
        /// 受けた頼み。
        #[save(2)]
        frame: Frame,
        /// 頼みの番地。
        #[save(3)]
        present: u32,
    },
    /// 放した物の参照の数を返す。
    #[save(3)]
    Released {
        /// 参照の数。
        #[save(1)]
        refs: u32,
    },
    /// CreateDevice か Reset の、画面の設定を戻した後の拒み。
    #[save(4)]
    Refused {
        /// 装置のポインタを書く番地 (Reset なら書かない)。
        #[save(1)]
        out: Option<u32>,
    },
}

/// 切り替えの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Change {
    /// 先に様式を戻す窓。
    #[save(1)]
    pub(super) leave: Option<Full>,
    /// 画面の大きさ。`None` なら替えない。
    #[save(2)]
    pub(super) screen: Option<[u32; 2]>,
    /// その後で覆う窓 (様式は覆う呼び出しが返す)。
    #[save(3)]
    pub(super) cover: Option<Full>,
    /// 終わりにすること。
    #[save(4)]
    pub(super) finish: Finish,
}

impl Change {
    /// `leave` の様式を戻し、画面を `screen` にして、`cover` を覆ってから `finish` をする切り替え。
    ///
    /// # 契約
    /// - 後: 渡した順の切り替え @test(sake::guests d3d8full::the_default_host_matches_windows)
    pub(super) const fn new(leave: Option<Full>, screen: Option<[u32; 2]>, cover: Option<Full>, finish: Finish) -> Change {
        Change { leave, screen, cover, finish }
    }
}

/// user32 の呼び出しの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 様式を戻した。
    #[save(1)]
    Left(#[save(1)] Box<Change>),
    /// 画面の大きさを替えた。
    #[save(2)]
    Moded(#[save(1)] Box<Change>),
    /// 窓を覆った (結果は前の様式)。
    #[save(3)]
    Covered(#[save(1)] Box<Change>),
}

impl Continues for D3d8 {
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Next, result: u32, _: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Left(change) => mode(ctx, *change),
            Next::Moded(change) => cover(ctx, *change),
            Next::Covered(mut change) => {
                if let Some(full) = change.cover.as_mut() {
                    full.style = result;
                }
                finish(ctx, *change)
            }
        }
    }
}

/// 今の画面の大きさ。
///
/// # 契約
/// - 後: ホストの画面の大きさ @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) const fn screen_size(ctx: &Ctx<'_, '_, D3d8>) -> [u32; 2] {
    let (width, height) = ctx.under().user.desktop.screen().size();
    [width.cast_unsigned(), height.cast_unsigned()]
}

/// 今の画面の表示の形 (幅・高さ・更新の速さ・形式)。
///
/// # 契約
/// - 後: 今の画面の大きさの [`DISPLAY_MODE`] @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) const fn display_mode(ctx: &Ctx<'_, '_, D3d8>) -> [u32; 4] {
    let [width, height] = screen_size(ctx);
    let [_, _, rate, format] = DISPLAY_MODE;
    [width, height, rate, format]
}

/// 窓 `window` を覆うための値: 覆っている `previous` があれば戻すときの値を継ぐ。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 戻すときの拡張の様式と画面の大きさ @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) fn covering(ctx: &Ctx<'_, '_, D3d8>, api: &'static str, window: u32, previous: Option<Full>) -> Result<Full, End> {
    let ex_style = match previous.filter(|full| full.window == window) {
        Some(full) => full.ex_style,
        None => ctx.under().user.window(window).ok_or(unsupported(api, D3d8Case::WindowMissing))?.ex_style,
    };
    let home = previous.map(|full| full.home).absent_with(Absent::Unset, || screen_size(ctx));
    let presented = previous.is_some_and(|full| full.presented);
    Ok(Full { window, style: 0, ex_style, home, presented })
}

/// 全画面にする前の画面の大きさ。
///
/// # 契約
/// - 後: 覆う前の画面の大きさ @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) const fn home(full: Full) -> [u32; 2] {
    full.home
}

/// user32 の入口 `name` を引数 `args` で呼び、戻ったら `next` を続ける。
fn call(ctx: &mut Ctx<'_, '_, D3d8>, name: &'static str, args: Vec<u32>, next: &Next) -> Result<Reply, End> {
    let target = ctx.entry_address(Dll::User32, name)?;
    Ok(leaf::call(ctx, target, args.into_iter().map(Arg::Value).collect(), next))
}

/// 切り替え `change` を始める。
///
/// # 契約
/// - 拒む: user32 の入口を呼べないか、終わりの仕事の失敗なら `End`
/// - 後: 様式を戻し、画面の大きさを替え、窓を覆ってから `change.finish` をする @test(sake::guests d3d8full::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 切り替えの途中で止まる
pub(super) fn run(ctx: &mut Ctx<'_, '_, D3d8>, mut change: Change) -> Result<Reply, End> {
    match change.leave.take() {
        Some(full) => call(ctx, "sake::Uncover", vec![full.window, full.style, full.ex_style], &Next::Left(Box::new(change))),
        None => mode(ctx, change),
    }
}

/// 画面の大きさを替える。
fn mode(ctx: &mut Ctx<'_, '_, D3d8>, mut change: Change) -> Result<Reply, End> {
    match change.screen.take() {
        Some([width, height]) => call(ctx, "sake::ScreenMode", vec![width, height], &Next::Moded(Box::new(change))),
        None => cover(ctx, change),
    }
}

/// 窓を覆う。
fn cover(ctx: &mut Ctx<'_, '_, D3d8>, change: Change) -> Result<Reply, End> {
    match change.cover {
        Some(full) => call(ctx, "sake::Cover", vec![full.window], &Next::Covered(Box::new(change))),
        None => finish(ctx, change),
    }
}

/// 切り替えの後の仕事。
fn finish(ctx: &mut Ctx<'_, '_, D3d8>, change: Change) -> Result<Reply, End> {
    match change.finish {
        Finish::Create { factory, creation, frame, present, out } => {
            const API: &str = "IDirect3D8::CreateDevice";
            let device = Device::of(factory, creation);
            let made = new_object(ctx, 1, Some(factory), Kind::Device(Box::new(device)))?;
            if let Some(full) = change.cover {
                ctx.dll_mut().full.insert(made, full);
            }
            equip(ctx, API, made, frame, Values::new())?;
            if creation[3] & super::device::FPU_PRESERVE == 0 {
                super::needs::use_single_precision(ctx)?;
            }
            ctx.set_last_error(if change.cover.is_some() { WinError::SUCCESS } else { WinError::ACCESS_DENIED })?;
            put_count(ctx, API, present, frame.count)?;
            put_words(ctx, API, out, &[made])?;
            Ok(Reply::Return(D3D_OK))
        }
        Finish::Reset { device, frame, present } => {
            const API: &str = "IDirect3DDevice8::Reset";
            match change.cover {
                Some(full) => ctx.dll_mut().full.insert(device, full),
                None => ctx.dll_mut().full.remove(&device),
            };
            let kept = strip(ctx, API, device)?;
            equip(ctx, API, device, frame, kept)?;
            put_count(ctx, API, present, frame.count)?;
            Ok(Reply::Return(D3D_OK))
        }
        Finish::Released { refs } => Ok(Reply::Return(refs)),
        Finish::Refused { out } => {
            if let Some(out) = out {
                put_words(ctx, "IDirect3D8::CreateDevice", out, &[0])?;
            }
            Ok(Reply::Return(INVALIDCALL))
        }
    }
}
