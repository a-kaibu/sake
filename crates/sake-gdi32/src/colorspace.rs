//! 論理的な色空間 (gdi32 の `CreateColorSpaceA`・`CreateColorSpaceW`・`GetColorSpace`・`SetColorSpace`・
//! `GetLogColorSpaceA`・`GetLogColorSpaceW`・`DeleteColorSpace`)。
//!
//! 全て Windows 実機 (guest/colorsp.golden と guest/colorspw.golden) で測った。
//! - LOGCOLORSPACE は署名・版・大きさ (A は 0x148、W は 0x24C ちょうど)・種類 (0・sRGB・Windows)・意図 (1・2・4・8) が
//!   合わなければ ERROR_INVALID_COLORSPACE。色度とガンマは確かめない。
//! - sRGB と Windows の種類は、渡した名前によらず sRGB のプロファイルの名前を答える。種類 0 は名前が空でなければならない。
//! - プロセスで初めて sRGB の名前を求めたとき (作るときか、標準の色空間を読むとき) だけ、最後のエラーが 2 になる。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::win::args::{DataLength, Hcolorspace, Hdc};
use super::dcattr::{Kept, default_color_space};
use super::deletion::Deletion;
use super::{Gdi, Hgdi, Life, Object};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use kome::Resource;

/// 色空間の関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "CreateColorSpaceA", create_color_space_a),
    api!(Gdi32, "CreateColorSpaceW", create_color_space_w),
    api!(Gdi32, "GetColorSpace", get_color_space),
    api!(Gdi32, "SetColorSpace", set_color_space),
    api!(Gdi32, "GetLogColorSpaceA", get_log_color_space_a),
    api!(Gdi32, "GetLogColorSpaceW", get_log_color_space_w),
    api!(Gdi32, "DeleteColorSpace", delete_color_space),
];

/// LCS_SIGNATURE ("PSOC") と版。
const SIGNATURE: u32 = 0x5053_4F43;
const VERSION: u32 = 0x400;
/// LCS_CALIBRATED_RGB・LCS_sRGB・LCS_WINDOWS_COLOR_SPACE。
const CALIBRATED: u32 = 0;
const SRGB: u32 = 0x7352_4742;
const WINDOWS: u32 = 0x5769_6E20;
/// 名前の手前の長さ (17 語)。
const HEAD: usize = 68;
/// LOGCOLORSPACEA と LOGCOLORSPACEW の長さ。
pub(crate) const LENGTH_A: u32 = 0x148;
pub(crate) const LENGTH_W: u32 = 0x24C;
/// ERROR_PROFILE_NOT_FOUND。
const PROFILE_NOT_FOUND: WinError = WinError::code::<2016>();
/// ERROR_INVALID_COLORSPACE。
const INVALID_COLORSPACE: WinError = WinError::code::<2017>();
/// ERROR_ICM_NOT_ENABLED。
const ICM_NOT_ENABLED: WinError = WinError::code::<2012>();
/// 色のプロファイルのディレクトリと、sRGB と Windows の種類の色空間の名前。
const PROFILES: &str = "C:\\Windows\\system32\\spool\\drivers\\color\\";
const SRGB_PROFILE: &str = "sRGB Color Space Profile.icm";

/// 色空間: 種類と意図と、色度とガンマの 12 語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ColorSpace {
    /// 種類 (0・sRGB・Windows)。
    #[save(1)]
    kind: u32,
    /// 意図 (1・2・4・8)。
    #[save(2)]
    intent: u32,
    /// lcsEndpoints の 9 語と、赤・緑・青のガンマ。確かめずにそのまま持つ。
    #[save(3)]
    shape: [u32; 12],
}

/// SetICMMode が初めて ON にするときの、色空間の変換の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Transform {
    /// 標準のオブジェクト: 作れて、最後のエラーは 0。
    Ready,
    /// 名前のある色空間: 作れて、最後のエラーは名前を初めて求めたときだけ変わる。
    Named,
    /// 種類 0 の色空間: 作れて、最後のエラーは ERROR_ACCESS_DENIED。
    Denied,
    /// 端点とガンマの無い種類 0 の色空間: 作れず ERROR_INVALID_PARAMETER。
    Invalid,
    /// 端点とガンマの一部だけが 0 の種類 0 の色空間 (Windows で測っていない)。
    Unmeasured,
}

impl ColorSpace {
    /// 標準の色空間 (GetStockObject の 20)。
    pub const STANDARD: ColorSpace = ColorSpace {
        kind: SRGB,
        intent: 4,
        shape: [0x6B91, 0x3DB8, 0x70E, 0x5793, 0xA9BA, 0x1BF4, 0x38AA, 0x188E, 0x12888, 0x23333, 0x23333, 0x23333],
    };

    /// 色の管理を初めて ON にするときの、この色空間の変換の作り方。
    ///
    /// # 契約
    /// - 後: 標準のオブジェクト (`stock`) は `Ready`、名前のあるものは `Named`、種類 0 は、端点とガンマの 12 語が全て 0 なら `Invalid`、どれも 0 でなければ `Denied`、他は `Unmeasured` @kani(gdi_color_transform) @test(sake::guests colorspw::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn transform(&self, stock: bool) -> Transform {
        if stock {
            Transform::Ready
        } else if self.profiled() {
            Transform::Named
        } else if self.shape.iter().all(|word| *word == 0) {
            Transform::Invalid
        } else if self.shape.iter().all(|word| *word != 0) {
            Transform::Denied
        } else {
            Transform::Unmeasured
        }
    }

    /// 種類が sRGB のプロファイルの名前を持つか。
    ///
    /// # 契約
    /// - 後: 種類が 0 でなければ真 @kani(gdi_color_space_head)
    /// - 変える: なし
    pub(crate) const fn profiled(&self) -> bool {
        self.kind != CALIBRATED
    }
}

/// LOGCOLORSPACE の見出しの 17 語 `head` を確かめて色空間にする。`length` は A か W の長さ。
///
/// # 契約
/// - 拒む: 署名・版・大きさ・種類・意図のどれかが合わなければ `None` @kani(gdi_color_space_head)
/// - 後: 種類・意図・残りの 12 語をそのまま持つ色空間 @kani(gdi_color_space_head) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (証明 gdi_color_space_head が全ての値を確かめる)
fn checked(head: [u32; 17], length: u32) -> Option<ColorSpace> {
    let [signature, version, size, kind, intent, _, _, _, _, _, _, _, _, _, _, _, _] = head;
    let mut shape = [0; 12];
    for (slot, word) in shape.iter_mut().zip(head.iter().skip(5)) {
        *slot = *word;
    }
    let known = signature == SIGNATURE && version == VERSION && size == length && matches!(kind, CALIBRATED | SRGB | WINDOWS) && matches!(intent, 1 | 2 | 4 | 8);
    known.then_some(ColorSpace { kind, intent, shape })
}

/// `bytes` の 4 バイトごとの語。
fn head_words(bytes: &[u8]) -> Option<[u32; 17]> {
    let (words, []) = bytes.as_chunks::<4>() else { return None };
    let mut head = [0; 17];
    if words.len() != head.len() {
        return None;
    }
    for (slot, word) in head.iter_mut().zip(words) {
        *slot = u32::from_le_bytes(*word);
    }
    Some(head)
}

/// 種類 0 の色空間に付けた名前が、色のプロファイルのディレクトリに無いと分かるか。
///
/// # 契約
/// - 後: 道筋の区切り (`\`・`/`・`:`) を含まず、sRGB のプロファイルの名前とも違えば真 @test(only_plain_unknown_names_are_missing)
/// - 変える: なし
fn missing_profile(name: &[u16]) -> bool {
    let folded = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_lowercase()),
        // ASCII でない単位はそのまま比べる。
        Err(std::num::TryFromIntError { .. }) => unit,
    };
    let plain = !name.iter().any(|unit| br"\/:".iter().any(|byte| *unit == u16::from(*byte)));
    plain && !name.iter().map(|unit| folded(*unit)).eq(SRGB_PROFILE.bytes().map(|byte| folded(u16::from(byte))))
}

/// `space` の LOGCOLORSPACE (`wide` なら W) から色空間を作る。
///
/// # 契約
/// - 拒む: 読めない LOGCOLORSPACE (Windows で測っていない)、種類 0 で道筋か sRGB のプロファイルの名前なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: 見出しが [`checked`] に合わなければ ERROR_INVALID_COLORSPACE で NULL。種類 0 で名前が空でなければ ERROR_PROFILE_NOT_FOUND で NULL。他は作ってハンドルを返し、初めて sRGB の名前を求めたときだけ最後のエラーを 2 にする @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, bool) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, space: u32, wide: bool) -> Result<Reply, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(space), HEAD).or_unsupported(api, Gdi32Case::UnreadableColorSpace)?;
    let head = head_words(&bytes).ok_or(state("LOGCOLORSPACE の語"))?;
    let Some(made) = checked(head, if wide { LENGTH_W } else { LENGTH_A }) else {
        return ctx.fail(INVALID_COLORSPACE, 0);
    };
    if !made.profiled() {
        let at = Va::new(space.wrapping_add(68));
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), at, if wide { 520 } else { 260 }).or_unsupported(api, Gdi32Case::UnreadableColorSpace)?;
        let units: Vec<u16> = if wide { bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect() } else { bytes.iter().map(|byte| u16::from(*byte)).collect() };
        let name: Vec<u16> = units.into_iter().take_while(|unit| *unit != 0).collect();
        if !name.is_empty() {
            if missing_profile(&name) {
                return ctx.fail(PROFILE_NOT_FOUND, 0);
            }
            return Err(unsupported(api, Gdi32Case::ColorProfile));
        }
    }
    let handle = ctx.dll_mut().insert(Object::ColorSpace(made, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    if made.profiled() {
        name_profile(ctx)?;
    }
    Ok(Reply::Return(handle.0))
}

/// sRGB のプロファイルの名前を求める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: プロセスで初めてなら最後のエラーを 2 (ERROR_FILE_NOT_FOUND) にする。二度目からは何も変えない @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn name_profile(ctx: &mut Ctx<'_, '_, Gdi>) -> Result<(), End> {
    if std::mem::replace(&mut ctx.dll_mut().profile_named, true) {
        return Ok(());
    }
    ctx.set_last_error(WinError::FILE_NOT_FOUND)
}

/// # 契約
/// - 拒む: `create` の拒むもの
/// - 後: LOGCOLORSPACEA の色空間 (`create`) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_color_space_a(ctx: &mut Ctx<'_, '_, Gdi>, (space,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreateColorSpaceA", space.get(), false)
}

/// # 契約
/// - 拒む: `create` の拒むもの
/// - 後: LOGCOLORSPACEW の色空間 (`create`) @test(sake::guests colorspw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_color_space_w(ctx: &mut Ctx<'_, '_, Gdi>, (space,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreateColorSpaceW", space.get(), true)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC の選んでいる色空間のハンドル (最後のエラーは変えない)。DC でなければ ERROR_INVALID_PARAMETER で NULL @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_color_space(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    match ctx.dll().dc_ref(Hgdi(dc.0)).map(|dc| dc.attributes.kept(Kept::Space)) {
        Some(space) => Ok(Reply::Return(space)),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// 色空間 `next` を選んだときの最後のエラー。
///
/// # 契約
/// - 拒む: なし
/// - 後: 前と同じなら `None` (変えない)。色の管理を ON にしたことのある DC か標準の色空間なら 0、他は ERROR_ICM_NOT_ENABLED @kani(gdi_color_space_selected) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: なし
const fn selected_error(same: bool, managed: bool, standard: bool) -> Option<WinError> {
    if same {
        None
    } else if managed || standard {
        Some(WinError::SUCCESS)
    } else {
        Some(ICM_NOT_ENABLED)
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル (Windows で測っていない) なら `End`
/// - 後: DC の色空間を替えて前のハンドルを返し、最後のエラーは [`selected_error`]。NULL の DC は ERROR_INVALID_HANDLE、色空間でないハンドルは ERROR_INVALID_COLORSPACE で NULL @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Hcolorspace)) -> Result<Reply, End>)]
fn set_color_space(ctx: &mut Ctx<'_, '_, Gdi>, (dc, space): (Hdc, Hcolorspace)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if ctx.dll().color_space(Hgdi(space.0)).is_none() {
        return ctx.fail(INVALID_COLORSPACE, 0);
    }
    choose(ctx, "SetColorSpace", dc.0, space.0)
}

/// DC の色空間を、在る色空間 `space` に替える (SetColorSpace と SelectObject)。
///
/// # 契約
/// - 拒む: DC でないハンドル (Windows で測っていない) なら `End`
/// - 後: 前のハンドルを返し、最後のエラーは [`selected_error`] @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (DC でなければ断る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn choose(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, space: u32) -> Result<Reply, End> {
    let managed = ctx.dll().managed.contains(&Hgdi(dc));
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(unsupported(api, Gdi32Case::NotDc))?;
    let old = current.attributes.keep(Kept::Space, space);
    match selected_error(old == space, managed, space == default_color_space().0) {
        Some(error) => ctx.fail(error, old),
        None => Ok(Reply::Return(old)),
    }
}

/// 色空間 `space` の LOGCOLORSPACE の見出しの 17 語 (`wide` なら W)。
///
/// # 契約
/// - 後: [`checked`] が同じ色空間に読む 17 語 @kani(gdi_color_space_told)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
const fn told_words(space: &ColorSpace, wide: bool) -> [u32; 17] {
    let [a, b, c, d, e, f, g, h, i, j, k, l] = space.shape;
    [SIGNATURE, VERSION, if wide { LENGTH_W } else { LENGTH_A }, space.kind, space.intent, a, b, c, d, e, f, g, h, i, j, k, l]
}

/// 色空間 `space` の LOGCOLORSPACE のバイト (`wide` なら W)。
///
/// # 契約
/// - 後: 17 語の見出しと名前。A は名前の NUL まで (残りの入れ物には触らない)、W は 0 で埋めた 0x24C バイト @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
pub(crate) fn log_bytes(space: &ColorSpace, wide: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in told_words(space, wide) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let parts = if space.profiled() { [PROFILES, SRGB_PROFILE] } else { ["", ""] };
    for byte in parts.iter().flat_map(|part| part.bytes()) {
        bytes.push(byte);
        if wide {
            bytes.push(0);
        }
    }
    if wide {
        bytes.resize(sake::guest::host_len(LENGTH_W), 0);
    } else {
        bytes.push(0);
    }
    bytes
}

/// 色空間 `space` を `size` バイトの `out` へ書く。
///
/// # 契約
/// - 拒む: 書けない出力先 (Windows で測っていない) なら `End`
/// - 後: 色空間でなければ ERROR_INVALID_PARAMETER、大きさが A か W の長さに足りなければ ERROR_INSUFFICIENT_BUFFER で FALSE。他は [`log_bytes`] を書いて TRUE で、初めて sRGB の名前を求めたときだけ最後のエラーを 2 にする @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 3], bool) -> Result<Reply, End>)]
fn read(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [space, out, size]: [u32; 3], wide: bool) -> Result<Reply, End> {
    let Some(found) = ctx.dll().color_space(Hgdi(space)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if size < if wide { LENGTH_W } else { LENGTH_A } {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &log_bytes(&found, wide)).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    if found.profiled() {
        name_profile(ctx)?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `read` の拒むもの
/// - 後: LOGCOLORSPACEA を書く (`read`) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `read` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hcolorspace, Va, DataLength)) -> Result<Reply, End>)]
fn get_log_color_space_a(ctx: &mut Ctx<'_, '_, Gdi>, (space, out, size): (Hcolorspace, Va, DataLength)) -> Result<Reply, End> {
    read(ctx, "GetLogColorSpaceA", [space.0, out.get(), size.0], false)
}

/// # 契約
/// - 拒む: `read` の拒むもの
/// - 後: LOGCOLORSPACEW を書く (`read`) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `read` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hcolorspace, Va, DataLength)) -> Result<Reply, End>)]
fn get_log_color_space_w(ctx: &mut Ctx<'_, '_, Gdi>, (space, out, size): (Hcolorspace, Va, DataLength)) -> Result<Reply, End> {
    read(ctx, "GetLogColorSpaceW", [space.0, out.get(), size.0], true)
}

/// # 契約
/// - 拒む: `Gdi::deletion` の断る種類 (色空間には無い) なら `End`
/// - 後: 標準の色空間は消さずに TRUE、作ったものは消して TRUE (GetObjectType の種類は残る)。DC に選んであるものと、色空間でないハンドルは FALSE。最後のエラーは変えない @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hcolorspace,)) -> Result<Reply, End>)]
fn delete_color_space(ctx: &mut Ctx<'_, '_, Gdi>, (space,): (Hcolorspace,)) -> Result<Reply, End> {
    let space = Hgdi(space.0);
    if ctx.dll().color_space(space).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    // 標準のオブジェクトは TRUE を返すだけで残る (guest/colorsp.golden の delete.stock と held.back)。
    match ctx.dll().deletion(space) {
        Deletion::Refuse(case) => Err(unsupported("DeleteColorSpace", case)),
        Deletion::Missing | Deletion::Destroy => Ok(Reply::Return(FALSE)),
        Deletion::Untouched => Ok(Reply::Return(TRUE)),
        Deletion::Keep | Deletion::Doom | Deletion::Remove => {
            ctx.dll_mut().keep_deleted(space);
            Ok(Reply::Return(TRUE))
        }
    }
}

impl Gdi {
    /// 色空間。
    ///
    /// # 契約
    /// - 拒む: 色空間でないか、消した色空間なら `None`
    /// - 後: 色空間 @test(sake::guests colorsp::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn color_space(&self, handle: Hgdi) -> Option<ColorSpace> {
        match self.get(handle) {
            Some(Object::ColorSpace(space, Life::Live)) => Some(*space),
            _ => None,
        }
    }

    /// 色空間を選んでいる DC があるか。
    ///
    /// # 契約
    /// - 後: 色空間 `handle` を選んでいる DC があるか (SaveDC で積んだ状態も) @test(sake::guests colorsp::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn color_space_in_use(&self, handle: Hgdi) -> bool {
        self.selected(handle, |state| state.attributes.color_space)
    }
}

#[cfg(test)]
mod tests {
    use super::missing_profile;

    /// 道筋と sRGB のプロファイルの名前だけは、無いと決めない。
    #[test]
    fn only_plain_unknown_names_are_missing() {
        let missing = |name: &str| missing_profile(&name.encode_utf16().collect::<Vec<_>>());
        assert!(missing("asb."));
        assert!(missing("ｓRGB Color Space Profile.icm"));
        assert!(!missing("C:\\a.icm"));
        assert!(!missing("srgb color space profile.icm"));
    }
}
