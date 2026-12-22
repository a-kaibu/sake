//! DirectDraw の照会 — GetCaps・GetDisplayMode・EnumSurfaces・GetFourCCCodes。どの版からも同じ関数を使い、記述の形と渡す面の版だけが違う。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。EnumSurfaces は DOESEXIST の
//! 組み合わせを要し、面は作ったのと逆の順で列挙する。GetFourCCCodes は DD_OK で個数を変えない。

use crate::win::cases::DdrawCase;
use super::api::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG, device, device_mut, laid_out, read_word, surface, write_out};
use super::faces::{DrawVersion, Faces, SurfaceVersion};
use super::refs::{children, core_of, draw_version, lend, new_object, retain, surface_face};
use super::surface::describe;
use super::{DDSCAPS_PRIMARYSURFACE, Kind, Owner, Surface};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::Reply;

/// 主面は写せない。
const DDERR_CANTDUPLICATE: u32 = 0x8876_0247;

const API_CAPS: &str = "IDirectDraw7::GetCaps";

/// CAPS7_DRIVER — 参照機の答え (ddcaps.golden)。欄は DWORD の番号と値。
const CAPS_DRIVER: &[(usize, u32)] = &[
    (0, 0x0000_017c),
    (1, 0x85d0_07c1),
    (2, 0xa06a_b200),
    (3, 0x0000_0200),
    (4, 0x0001_54e0),
    (15, 0xffff_0000),
    (16, 0xff1e_0000),
    (19, 0x0000_0018),
    (31, 0x0000_1000),
    (33, 0x3046_727c),
    (43, 0x0000_0040),
    (52, 0x0000_1000),
    (54, 0x0000_0040),
    (63, 0x0000_1000),
    (79, 0x85d0_07c1),
    (80, 0xa062_b200),
    (81, 0x0000_0200),
    (82, 0x0001_54e0),
    (89, 0x0000_1000),
    (91, 0x3046_727c),
    (92, 0x0000_0200),
];

/// CAPS7_HEL — 参照機の HEL の答え (ddcaps.golden)。
const CAPS_HEL: &[(usize, u32)] = &[
    (0, 0x0000_017c),
    (1, 0xf4c0_8241),
    (2, 0x0000_0001),
    (3, 0x0000_0200),
    (4, 0x0003_fce3),
    (6, 0x0000_0347),
    (14, 0x0000_0400),
    (25, 0x0000_0001),
    (31, 0x0000_1000),
    (32, 0x8000_0000),
    (33, 0x0042_1350),
    (43, 0xf4c0_8241),
    (44, 0x0000_0200),
    (45, 0x0003_fce3),
    (46, 0x0000_0001),
    (52, 0x0000_1000),
    (53, 0x8000_0000),
    (54, 0xf4c0_8241),
    (55, 0x0000_0200),
    (56, 0x0003_fce3),
    (57, 0x0000_0001),
    (63, 0x0000_1000),
    (64, 0x8000_0000),
    (65, 0xf4c0_8241),
    (66, 0x0000_0200),
    (67, 0x0003_fce3),
    (68, 0x0000_0001),
    (74, 0x0000_1000),
    (75, 0x8000_0000),
    (79, 0xf4c0_8241),
    (80, 0x0000_0001),
    (81, 0x0000_0200),
    (82, 0x0003_fce3),
    (83, 0x0000_0001),
    (89, 0x0000_1000),
    (90, 0x8000_0000),
    (91, 0x0042_1350),
    (92, 0x0000_0200),
];

/// ひとつの構造に能力を書く。大きさに収まる欄だけ書く。
///
/// # 契約
/// - 前: `out` は `size` バイトの領域
/// - 拒む: なし
/// - 後: 表の収まる欄が `out` に入る
/// - 変える: out
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], u32, &[(usize, u32)]))]
fn fill_caps(out: &mut [u8], size: u32, table: &[(usize, u32)]) {
    let size = crate::guest::host_len(size);
    for &(index, value) in table {
        let at = index.wrapping_mul(4);
        if at.wrapping_add(4) <= size && let Some(slot) = out.get_mut(at..at.wrapping_add(4)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答えを構造に書いて DD_OK。大きさの合わない構造や NULL なら E_INVALIDARG @test(sake::guests ddcaps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, driver, hel): (u32, u32, u32)) -> Result<Reply, End> {
    device(ctx.dll(), API_CAPS, this)?;
    if driver == 0 && hel == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 大きさの欄が 0x13c・0x16c・0x17c のいずれかでなければ E_INVALIDARG。先に両方確かめてから書く。
    let mut sides = Vec::new();
    for (target, table) in [(driver, CAPS_DRIVER), (hel, CAPS_HEL)] {
        if target != 0 {
            let size = read_word(ctx, API_CAPS, target)?;
            if !matches!(size, 0x13c | 0x16c | 0x17c) {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            sides.push((target, table, size));
        }
    }
    for (target, table, size) in sides {
        let mut out = vec![0u8; crate::guest::host_len(size)];
        fill_caps(&mut out, size, table);
        write_out(ctx, API_CAPS, target, &out)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// 表示の周波数 (GetDisplayMode の答え)。
pub(super) const NOW_RATE: u32 = 60;

/// モードの記述の形: DirectDraw 4 からの DDSURFACEDESC2 と、2 までの DDSURFACEDESC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescForm {
    /// 0x7c バイト。
    Second,
    /// 0x6c バイト。DDSURFACEDESC2 と同じ並びで、能力の最初の語で終わる。
    First,
}

impl DescForm {
    /// 記述の大きさ。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: DDSURFACEDESC2 なら 0x7c、DDSURFACEDESC なら 0x6c @test(sake::guests ddrate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    #[flux_rs::spec(fn(DescForm) -> u32)]
    pub(super) const fn size(self) -> u32 {
        match self {
            Self::Second => 0x7c,
            Self::First => 0x6c,
        }
    }

    /// EnumDisplayModes の枠のうち、呼び返しへ渡す記述と引数と戻り先の他の分のバイト数。
    ///
    /// 呼び返しに入ったときのスタックポインタは、EnumDisplayModes に入ったときより版 1・2 で 0x280、版 4・7 で 0x1c0 だけ低い
    /// (Windows 実機 guest/ddresidue.golden)。呼び返しが書かずに読む語 (体験版 4025 の dmSize) は、この深さで決まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 記述の大きさと、引数二つと戻り先 (12) を足すと、測った深さになる @kani(ddraw_callback_depth) @test(sake::guests ddresidue::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    #[flux_rs::spec(fn(DescForm) -> u32)]
    pub(super) const fn frame(self) -> u32 {
        match self {
            Self::Second => 0x138,
            Self::First => 0x208,
        }
    }
}

/// モードの記述の 0 でない語の位置と値。実機の配置 (ddrate.golden)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 大きさ・旗 0x4100e・縦横・行のバイト数・周波数と、色のマスクのある画素の形式。位置は小さい順 @kani(ddraw_mode_words) @test(sake::guests ddrate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 縦横と深さはどの値でも (写すだけ)
#[flux_rs::spec(fn((u32, u32, u32), u32, DescForm) -> [(usize, u32); 12])]
pub(super) const fn mode_words((width, height, bpp): (u32, u32, u32), rate: u32, form: DescForm) -> [(usize, u32); 12] {
    [
        (0, form.size()),
        (4, 0x4100e),
        (8, height),
        (12, width),
        (16, width.wrapping_mul(bpp / 8)),
        (24, rate),
        (0x48, 0x20),
        (0x4c, 0x40),
        (0x54, bpp),
        (0x58, 0x00ff_0000),
        (0x5c, 0x0000_ff00),
        (0x60, 0x0000_00ff),
    ]
}

/// モード (幅・高さ・深さ) と書き換えの周波数 (0 は渡さない) の記述。
///
/// # 契約
/// - 拒む: 失敗しない (欄の位置は定数で構造に収まる)
/// - 後: [`mode_words`] を置いた、`form` の大きさの記述 @test(sake::guests ddrate::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 縦横と深さはどの値でも (写すだけ)
#[flux_rs::spec(fn((u32, u32, u32), u32, DescForm) -> Result<Vec<u8>, End>)]
pub(super) fn mode_desc(mode: (u32, u32, u32), rate: u32, form: DescForm) -> Result<Vec<u8>, End> {
    let whole: [u8; 0x7c] = laid_out(&mode_words(mode, rate, form))?;
    let size = usize::try_from(form.size()).map_err(|_| crate::win::state("記述の大きさ"))?;
    Ok(whole.into_iter().take(size).collect())
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: いまの表示モードを、呼んだ版の形 ([`DescForm`]) の記述で書いて DD_OK @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDisplayMode";
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e。縦横と深さは SetDisplayMode で変わる (ddmode.golden)。
    let mode = device(ctx.dll(), API, this)?.mode;
    let form = draw_version(ctx.dll(), API, this)?.surface().form();
    write_out(ctx, API, desc, &mode_desc(mode, NOW_RATE, form)?)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり DD_OK。個数は呼んだ側の値のまま @test(sake::guests ddcaps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_four_cc_codes(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _count, _codes): (u32, u32, u32)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::GetFourCCCodes", this)?;
    Ok(Reply::Return(DD_OK))
}

const API_ENUM: &str = "IDirectDraw7::EnumSurfaces";

/// 列挙を始めたときに並べた面: 番地と作った順の番号 ([`super::Object::serial`])。
///
/// 呼び返しの中でゲストは面を手放し (参照が尽きれば消える)、同じ番地に新しいオブジェクトを作りうる。並べたときに
/// 確かめた「面がある」は、呼び返しが戻った後には信じられない。並べた面へは [`Listed::live`] で照らし直してからだけ
/// 届く (番地だけを取り出す口は無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    at: u32,
    serial: u64,
}

impl Listed {
    /// 並べた面が今もあれば (同じ番地に同じ番号の面)、その番地。
    ///
    /// # 契約
    /// - 拒む: 番地のオブジェクトが無いか、番号が違うか (後から作った別のオブジェクト)、面でなければ `None`
    /// - 後: 並べた面の番地 @test(sake::guests ddenumref::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Listed, &Ddraw) -> Option<u32>)]
    fn live(self, ddraw: &Ddraw) -> Option<u32> {
        let object = ddraw.objects.get(&self.at)?;
        (object.serial == self.serial && matches!(object.kind, Kind::Surface(_))).then_some(self.at)
    }
}

/// 面の列挙の続き: 呼び返しと、渡す面の版と、残りの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walk {
    /// 呼び返しのアドレス。
    target: u32,
    /// 呼び返しに渡すデータ。
    context: u32,
    /// 渡す面の版。
    version: SurfaceVersion,
    /// 残りの面 (末尾が次)。
    rest: Vec<Listed>,
}

impl Walk {
    /// 面 `surfaces` (渡す順) の列挙。
    ///
    /// # 契約
    /// - 拒む: 面のオブジェクトが無ければ `End` (内部の不変条件の違反)
    /// - 後: 並べた面を順に、`version` の番地と形の記述で渡す列挙 @test(sake::guests ddrefs::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Ddraw, u32, u32, SurfaceVersion, &[u32]) -> Result<Walk, End>)]
    pub(super) fn new(ddraw: &Ddraw, target: u32, context: u32, version: SurfaceVersion, surfaces: &[u32]) -> Result<Self, End> {
        let mut rest = Vec::new();
        for at in surfaces.iter().rev() {
            let object = ddraw.objects.get(at).ok_or(crate::win::state("列挙の面のオブジェクト"))?;
            rest.push(Listed { at: *at, serial: object.serial });
        }
        Ok(Self { target, context, version, rest })
    }

    /// 末尾から、もう無い面を除いて取り出した、まだある面。
    ///
    /// # 契約
    /// - 後: まだある最後の面の番地。無ければ `None` @test(sake::guests ddenumref::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &Ddraw) -> Option<u32>)]
    fn next(&mut self, ddraw: &Ddraw) -> Option<u32> {
        while let Some(listed) = self.rest.pop() {
            if let Some(surface) = listed.live(ddraw) {
                return Some(surface);
            }
        }
        None
    }
}

/// 残りの面のうち、まだある次の面の参照を一つ足して呼び返しを呼ぶ。まだある面が無ければ DD_OK で終える。
///
/// 実機 (guest/ddenumref.golden): 呼び返しへ渡す面は参照を一つ足してある (呼び返しの中で 2、手放さなければ列挙の後も 2)。
/// まだ渡していない面を呼び返しの中で参照が尽きるまで手放すと、その面は渡さない (drop-calls=1)。
///
/// # 契約
/// - 拒む: 参照の数か区画が尽きれば `Limit`
/// - 後: もう無い面を除いて、まだある次の面に参照を一つ足し、列挙の版の番地と記述で呼び返しを呼び、続きは残りの面。まだある面が無ければ DD_OK @test(sake::guests ddenumref::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 版の番地を作った後で参照の数が尽きる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Walk) -> Result<Reply, End>)]
pub(super) fn call_surface(ctx: &mut Ctx<'_, '_, Ddraw>, mut walk: Walk) -> Result<Reply, End> {
    let Some(core) = walk.next(ctx.dll()) else { return Ok(Reply::Return(DD_OK)) };
    let face = surface_face(ctx, API_ENUM, core, walk.version)?;
    retain(ctx, API_ENUM, face)?;
    let desc = describe(surface(ctx.dll(), API_ENUM, core)?, 0, walk.version.form());
    let args = vec![Arg::Value(face), Arg::Block(desc), Arg::Value(walk.context)];
    Ok(Reply::Call(Callback { target: walk.target, args, then: Then::DDrawEnumSurfaces(walk) }))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機どおり、この DirectDraw の面を作ったのと逆の順で、呼んだ版の面の番地に参照を一つ足して呼び返す。呼び返しが NULL か、探索と実在の
///   組み合わせでない旗なら E_INVALIDARG @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddcaps::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, _desc, context, target): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let version = draw_version(ctx.dll(), API_ENUM, this)?.surface();
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 探索の旗 (ALL/MATCH/NOMATCH) だけでは E_INVALIDARG。CANBECREATED か DOESEXIST を伴う。
    let search = flags & 0x7;
    let existence = flags & 0x18;
    if search == 0 || existence == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 面は作ったのと逆の順で並ぶ (ddcaps.golden — 先に 3D の面)。
    let mut surfaces = Vec::new();
    for at in children(ctx.dll(), core_of(ctx.dll(), this)).into_iter().rev() {
        if matches!(super::api::kind(ctx.dll(), API_ENUM, at)?, Kind::Surface(_)) {
            surfaces.push(at);
        }
    }
    let walk = Walk::new(ctx.dll(), target, context, version, &surfaces)?;
    call_surface(ctx, walk)
}

/// 呼び返しが戻った後。0 ならそこで止めて DD_OK、さもなければ残りの面のうちまだある次の面を呼ぶ。
///
/// # 契約
/// - 拒む: 参照の数か区画が尽きれば `Limit`
/// - 後: 結果が 0 なら DD_OK、さもなければ残りの面で [`call_surface`] @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddenumref::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`call_surface`] に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Walk, u32) -> Result<Reply, End>)]
pub fn enum_surfaces_returned(ctx: &mut Ctx<'_, '_, Ddraw>, walk: Walk, result: u32) -> Result<Reply, End> {
    if result == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    call_surface(ctx, walk)
}

const API_MODES: &str = "IDirectDraw7::EnumDisplayModes";

/// 参照機の表示モードの表 (ddenum.golden) — 幅・高さ・深さ。全部 32 ビット。
const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 32),
    (720, 480, 32),
    (720, 576, 32),
    (800, 600, 32),
    (1024, 768, 32),
    (1152, 864, 32),
    (1176, 664, 32),
    (1280, 720, 32),
    (1280, 768, 32),
    (1280, 800, 32),
    (1280, 960, 32),
    (1280, 1024, 32),
    (1360, 768, 32),
    (1366, 768, 32),
    (1440, 1080, 32),
    (1600, 900, 32),
    (1600, 1024, 32),
    (1600, 1200, 32),
    (1680, 1050, 32),
    (1920, 1080, 32),
    (1920, 1200, 32),
    (1920, 1440, 32),
    (2560, 1440, 32),
    (1440, 900, 32),
    (1280, 1440, 32),];

/// 参照機のどのモードも持つリフレッシュレート (ddrate.golden の旗 1 の並び)。
const RATES: [u32; 3] = [60, 100, 75];

/// 列挙がリフレッシュレートをどう渡すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    /// モードを一度ずつ渡し、レートの欄は 0。
    Unasked,
    /// モードとレートの組を全て渡す (DDEDM_REFRESHRATES)。
    Each,
}

impl Refresh {
    /// 列挙の旗の意味。DDEDM_STANDARDVGAMODES (2) は参照機の答えを変えない (ddrate.golden の旗 2 と 3)。
    ///
    /// # 契約
    /// - 拒む: DDEDM_REFRESHRATES と DDEDM_STANDARDVGAMODES の他の旗なら `None` @kani(ddraw_mode_flags)
    /// - 後: DDEDM_REFRESHRATES があれば `Each`、無ければ `Unasked` @kani(ddraw_mode_flags)
    ///
    /// 篩型で絞らない: 旗はどの値でも (照らすだけ)
    #[flux_rs::spec(fn(u32) -> Option<Refresh>)]
    pub(super) const fn of_flags(flags: u32) -> Option<Self> {
        match flags {
            0 | 2 => Some(Self::Unasked),
            1 | 3 => Some(Self::Each),
            _ => None,
        }
    }

    /// 一つのモードに渡すレートの並び。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: `Unasked` なら 0 の一つ、`Each` なら [`RATES`] @test(sake::guests ddrate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    #[flux_rs::spec(fn(Refresh) -> &[u32])]
    const fn rates(self) -> &'static [u32] {
        match self {
            Self::Unasked => &[0],
            Self::Each => &RATES,
        }
    }
}

/// 列挙の全ての呼び返しに同じもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// リフレッシュレートの渡し方。
    refresh: Refresh,
    /// 記述の形。
    form: DescForm,
}

/// `next` 番目に渡すモードの幅・高さ・深さとレート。
///
/// # 契約
/// - 拒む: 全て渡し終えた番号なら `None`
/// - 後: モードの順に、モードごとにレートの並びの順 @test(sake::guests ddrate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize, Refresh) -> Option<((u32, u32, u32), u32)>)]
fn mode_at(next: usize, refresh: Refresh) -> Option<((u32, u32, u32), u32)> {
    let rates = refresh.rates();
    let mode = MODES.get(next.checked_div(rates.len())?)?;
    let rate = rates.get(next.checked_rem(rates.len())?)?;
    Some((*mode, *rate))
}

/// モードをひとつ列挙して呼び返しを呼ぶ。
///
/// # 契約
/// - 拒む: 記述を組めなければ `End`
/// - 後: 番号のモードの記述で、[`DescForm::frame`] の分だけ深い所の呼び返しを呼び、続きは次の番号。全て渡し終えていれば DD_OK @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize, Listing, u32, u32) -> Result<Reply, End>)]
fn call_mode(next: usize, listing: Listing, target: u32, context: u32) -> Result<Reply, End> {
    let Some((mode, rate)) = mode_at(next, listing.refresh) else {
        return Ok(Reply::Return(DD_OK));
    };
    // 記述は GetDisplayMode と同じ配置 (ddcaps.golden で測定) — 大きさ・flags・縦横と画素の形式。レートがあれば旗は同じまま欄だけが入る。
    let desc = mode_desc(mode, rate, listing.form)?;
    let args = vec![Arg::Frame(listing.form.frame()), Arg::Block(desc), Arg::Value(context)];
    Ok(Reply::Call(Callback { target, args, then: Then::DDrawEnumModes { target, context, next: next.wrapping_add(1), listing } }))
}

/// # 契約
/// - 拒む: DirectDraw 本体でないか、絞り込みの記述か [`Refresh::of_flags`] の知らない旗があれば `End`
/// - 後: 実機どおり参照機のモードを小さい順に全部、呼んだ版の形の記述で呼び返す。旗 1 ならモードごとにリフレッシュレートの順。呼び返しが NULL なら E_INVALIDARG。
///   実機は呼び返しが 0 を返しても止めない (ddenum.golden の edm-stop-n) @test(sake::guests ddenum::the_default_host_matches_windows) @test(sake::guests ddrate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests ddenum::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_display_modes(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, desc, context, target): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let form = draw_version(ctx.dll(), API_MODES, this)?.surface().form();
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match Refresh::of_flags(flags) {
        Some(refresh) if desc == 0 => call_mode(0, Listing { refresh, form }, target, context),
        Some(_) | None => Err(unsupported(API_MODES, DdrawCase::EnumFlagsOrFilter)),
    }
}

/// 呼び返しが戻った後。実機は結果に関わらず最後まで列挙する。
///
/// # 契約
/// - 拒む: 記述を組めなければ `End`
/// - 後: 結果に関わらず次のモードを呼び、最後なら DD_OK @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests ddenum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, usize, Listing, u32) -> Result<Reply, End>)]
pub fn enum_modes_returned(target: u32, context: u32, next: usize, listing: Listing, _result: u32) -> Result<Reply, End> {
    call_mode(next, listing, target, context)
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — caps に 0x1000 (DDSCAPS_TEXTURE) があれば total 0xffff0000・free 0xff1e0000、
///   なければ total 0xc0000000・free 0xbf1f0000 を書いて DD_OK @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_available_vid_mem(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps, total, free): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetAvailableVidMem";
    device(ctx.dll(), API, this)?;
    let caps_word = read_word(ctx, API, caps)?;
    // 実機 (ddenum.golden): free は total よりちょうど 0xe10000 少ない。
    let (total_v, free_v) = if caps_word & 0x1000 != 0 { (0xffff_0000_u32, 0xff1e_0000_u32) } else { (0xc000_0000_u32, 0xbf1f_0000_u32) };
    write_out(ctx, API, total, &total_v.to_le_bytes())?;
    write_out(ctx, API, free, &free_v.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 走査線の番号 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_scan_line(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetScanLine";
    device(ctx.dll(), API, this)?;
    write_out(ctx, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 垂直帰線の状態 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_vertical_blank_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetVerticalBlankStatus";
    device(ctx.dll(), API, this)?;
    write_out(ctx, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// DEVICE_IDENTIFIER — 参照機の装置の識別 (ddquery.golden)。欄は DWORD の番号と値。
/// 文字列は先頭に固定で入る: szDriver 512 バイト・szDescription 512 バイト。
const DEVICE_IDENTIFIER: &[(usize, u32)] = &[
    (0, 0x646c_766e),
    (1, 0x2e64_6d75),
    (2, 0x006c_6c64),
    (3, 0x6574_7379),
    (4, 0x5c32_336d),
    (5, 0x7669_7244),
    (6, 0x7453_7265),
    (7, 0x5c65_726f),
    (8, 0x656c_6946),
    (9, 0x6f70_6552),
    (10, 0x6f74_6973),
    (11, 0x6e5c_7972),
    (12, 0x6964_5f76),
    (13, 0x6769_7073),
    (14, 0x666e_692e),
    (15, 0x646d_615f),
    (16, 0x635f_3436),
    (17, 0x3632_3563),
    (18, 0x3363_6363),
    (19, 0x6637_3832),
    (20, 0x5c64_6335),
    (21, 0x646c_766e),
    (22, 0x2e64_6d75),
    (23, 0x006c_6c64),
    (128, 0x4449_564e),
    (129, 0x4720_4149),
    (130, 0x726f_4665),
    (131, 0x5220_6563),
    (132, 0x3220_5854),
    (133, 0x2030_3830),
    (134, 0x0000_6954),
    (258, 0x0000_10de),
    (259, 0x0000_1e07),
    (260, 0x37c4_1458),
    (261, 0x0000_00a1),
    (262, 0xd7b7_1e3e),
    (263, 0x11cf_5d47),
    (264, 0x17c4_77e8),
    (265, 0x35cd_c20e),
    (266, 0x0000_0001),];

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — 100 (0x64) Hz を書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_monitor_frequency(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetMonitorFrequency";
    device(ctx.dll(), API, this)?;
    write_out(ctx, API, out, &0x64u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: 主面が無ければ面を書かず DDERR_NOTFOUND。あれば参照を一つ足して書いて DD_OK。渡す版は、IDirectDraw7・4 なら同じ番号の版、前の版なら主面を作った版 @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetGDISurface";
    let Some(primary) = device(ctx.dll(), API, this)?.primary else { return Ok(Reply::Return(DDERR_NOTFOUND)) };
    let version = draw_version(ctx.dll(), API, this)?;
    let face = if version.held() { surface_face(ctx, API, primary, version.surface())? } else { primary };
    lend(ctx, API, out, face)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機 (主面の無い・排他でない状態) は 0x887600ff @test(sake::guests ddquery::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn flip_to_gdi_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::FlipToGDISurface", this)?;
    Ok(Reply::Return(0x8876_00ff))
}

/// GetDC の DC `hdc` を開いている面。
///
/// # 契約
/// - 拒む: どの面も `hdc` を開いていなければ `None`
/// - 後: 面の本体の番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, u32) -> Option<u32>)]
fn surface_of_dc(ddraw: &Ddraw, hdc: u32) -> Option<u32> {
    for (at, object) in &ddraw.objects {
        if let Kind::Surface(surface) = &object.kind
            && surface.dc == Some(hdc)
        {
            return Some(*at);
        }
    }
    None
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、書けない出力先なら `End`
/// - 後: NULL の出力先は E_INVALIDARG、GetDC の DC でなければ NULL を書いて DDERR_NOTFOUND。面の [`super::faces::DrawVersion::from_dc`] の版に参照を一つ足して書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hdc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetSurfaceFromDC";
    let version = draw_version(ctx.dll(), API, this)?.from_dc();
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc) else {
        write_out(ctx, API, out, &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let face = surface_face(ctx, API, core, version)?;
    lend(ctx, API, out, face)?;
    Ok(Reply::Return(DD_OK))
}

/// ddraw.dll の関数 GetSurfaceFromDC: DC の面と、面の DirectDraw の表示の装置の DC。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: `out` が NULL なら E_INVALIDARG、`device_dc` が NULL なら面へ NULL を書いて E_INVALIDARG、GetDC の DC でなければ両方へ NULL を書いて DDERR_NOTFOUND。
///   ほかは IDirectDrawSurface に参照を一つ足して書き、画面の DC を書いて DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 画面の DC を用意してから面を渡す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (hdc, out, device_dc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetSurfaceFromDC";
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if device_dc == 0 {
        write_out(ctx, API, out, &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = surface_of_dc(ctx.dll(), hdc) else {
        write_out(ctx, API, out, &[0; 4])?;
        write_out(ctx, API, device_dc, &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let maker = surface(ctx.dll(), API, core)?.owner.face;
    let known = device(ctx.dll(), API, maker)?.screen_dc;
    let screen = match known {
        Some(screen) => screen,
        None => super::needs::screen_dc(ctx)?.0,
    };
    device_mut(ctx.dll_mut(), API, maker)?.screen_dc = Some(screen);
    let face = surface_face(ctx, API, core, SurfaceVersion::First)?;
    lend(ctx, API, out, face)?;
    write_out(ctx, API, device_dc, &screen.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 参照機の識別 (nvldumd.dll・NVIDIA GeForce RTX 2080 Ti) を、呼んだ版の構造の大きさだけ書いて DD_OK。
///   NULL なら E_INVALIDARG @test(sake::guests ddquery::the_default_host_matches_windows) @test(sake::guests ddlisted::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_device_identifier(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, _flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDeviceIdentifier";
    device(ctx.dll(), API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 大きさの欄の無い構造。IDirectDraw7 だけが、最後に dwWHQLLevel を持つ (ddlisted.golden)。
    let size = match draw_version(ctx.dll(), API, this)? {
        DrawVersion::First | DrawVersion::Second | DrawVersion::Fourth => 0x428,
        DrawVersion::Seventh => 0x42c,
    };
    let mut bytes = vec![0u8; crate::guest::host_len(size)];
    fill_caps(&mut bytes, size, DEVICE_IDENTIFIER);
    write_out(ctx, API, out, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の規則 — 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。
///   無いモードや幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::guests ddmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddmode::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp, refresh, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetDisplayMode";
    device(ctx.dll(), API, this)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags & !1 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if refresh != 0 {
        return Err(unsupported(API, DdrawCase::RefreshRate));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (0x80004001 — sdm-w0/h0/bpp0/bpp12/huge/bogus)。
    if !MODES.contains(&(width, height, bpp)) {
        return Ok(Reply::Return(0x8000_4001));
    }
    device_mut(ctx.dll_mut(), API, this)?.mode = (width, height, bpp);
    Ok(Reply::Return(DD_OK))
}

/// IDirectDraw の SetDisplayMode。リフレッシュレートと旗を受け取らない。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: リフレッシュレートと旗が 0 の [`set_display_mode`] @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests ddlegacy::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_display_mode_first(ctx: &mut Ctx<'_, '_, Ddraw>, (this, width, height, bpp): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_display_mode(ctx, (this, width, height, bpp, 0, 0))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 表示モードを参照機の既定 (2560×1440・32) に戻して DD_OK @test(sake::guests ddmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn restore_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::RestoreDisplayMode";
    device(ctx.dll(), API, this)?;
    device_mut(ctx.dll_mut(), API, this)?.mode = (2560, 1440, 32);
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 作ってあるオブジェクトなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize_dd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _guid): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Initialize";
    device(ctx.dll(), API, this)?;
    // 実機: GUID に関わらず 0x88760005 (ddrest.golden)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ DDERR_NOEXCLUSIVEMODE (0x887600e1)。排他なら縮めるものの無いエミュレーションでは DD_OK @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn compact(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::Compact";
    // 実機: 排他でないとき 0x887600e1 (ddrest.golden)。
    if device(ctx.dll(), API, this)?.exclusive {
        Ok(Reply::Return(DD_OK))
    } else {
        Ok(Reply::Return(0x8876_00e1))
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体か面でない、読めない引数か書けない出力先なら `End`
/// - 後: 面か出力先が NULL なら E_INVALIDARG、主面なら DDERR_CANTDUPLICATE。面の写し — 同じ画素の番地を見るもう一つの面を、呼んだ版で作って DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後や番地を書く途中で止まる @test(sake::guests ddrest::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn duplicate_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, surf, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::DuplicateSurface";
    device(ctx.dll(), API, this)?;
    if surf == 0 || out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let version = draw_version(ctx.dll(), API, this)?.surface();
    let original = surface(ctx.dll(), API, surf)?;
    if original.is(DDSCAPS_PRIMARYSURFACE) {
        return Ok(Reply::Return(DDERR_CANTDUPLICATE));
    }
    // 実機: 写しは DirectDraw と IDirect3D7 の参照を持たず、画素を最後まで持つ面が元の分を持つ (ddrefs.golden の copied・one)。
    let copy = Surface { owner: Owner { face: this, refs: 0 }, d3d7: None, owns_backing: false, faces: Faces::new(version), locks: Vec::new(), dc: None, ..original.clone() };
    let addr = new_object(ctx, version.interface(), Kind::Surface(copy))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ 0x887602b4 @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn start_mode_test(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _modes, _count, _flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::StartModeTest";
    // 実機: 排他でないとき NULL でも flags でも 0x887602b4 (ddrest.golden)。排他での試験は測っていない。
    if device(ctx.dll(), API, this)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveTestMode));
    }
    Ok(Reply::Return(0x8876_02b4))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 排他でなければ E_INVALIDARG で timeout を変えない @test(sake::guests ddrest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn evaluate_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _flags, _timeout): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::EvaluateMode";
    // 実機: 排他でないとき flags 0 でも 1 でも E_INVALIDARG、timeout は変わらない (ddrest.golden)。排他での評価は測っていない。
    if device(ctx.dll(), API, this)?.exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveEvaluate));
    }
    Ok(Reply::Return(E_INVALIDARG))
}
