//! フォント: 論理フォントを作る CreateFontIndirectA・CreateFontIndirectW・CreateFontA と、GetObject のフォント。
//!
//! 全て Windows 実機 (guest/fonts.golden と guest/stock.golden、1252 の CI の画面) で測った:
//! - CreateFontIndirectA は LOGFONTA の名前の前の 28 バイトを値を確かめずにそのまま覚え (高さ 0・負の幅・太さ 1001・
//!   -1、印のバイト 2・0x80・0xFF、精度と品質の 0xFF も)、名前は最初の NUL まで、多くても 31 バイト (32 バイトの名前は
//!   31 バイトに切る) を覚える。同じ LOGFONTA からでも別のハンドルを作る。NULL は最後のエラーを変えずに NULL。
//! - GetObjectA・GetObjectW が書くバイトは [`super::logfont`]。
//! - CreateFontA (guest/createfont.golden) は引数の LOGFONTA を作るのと同じ: 高さ・幅・傾き 2 つ・太さはそのまま、
//!   BYTE の欄 (斜体・下線・取り消し線・文字集合・精度 2 つ・品質・形) は引数の下位のバイトだけ (0x1FF は 0xFF、
//!   0x1234 は 0x34)、名前は最初の NUL まで、多くても 31 バイト (40 バイトの名前も 31 バイトに切る)。NULL の名前は空の
//!   名前。CP932 の名前のバイトもそのまま覚える (1252 の画面で測った。932 の画面では CP932 として正しい名前だけを扱う)。
//!   同じ引数からでも別のハンドルを作り、最後のエラーは変えない。
//! - CreateFontIndirectW (日本語版 Windows 実機 guest/fontw.ja-golden): LOGFONTW の名前の前の 28 バイトは A と同じく
//!   そのまま覚え、名前 (最初の NUL まで、多くても 32 単位) は既定の ANSI コードページのバイトにして覚える。GetObjectA は
//!   そのバイトを書き、32 バイトちょうどなら NUL を書かない (32 単位の ASCII、16 文字の全角)。NULL は最後のエラーを
//!   変えずに NULL。W の関数が書いた名前の欄は NUL の後ろまで覚え、GetObjectW がそのまま返す (guest/objectw.golden)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::{DataLength, Reserved};
use crate::cases::Gdi32Case;
use sake::win::abi::{self, Guest};
use crate::{Life, Object};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use crate::object::Form;
use super::system::Choice;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::{Gdi, Hgdi};

/// 論理フォントを作る関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "CreateFontIndirectA", narrow pure(making) calls::create_font_indirect_a),
    api!(Gdi32, "CreateFontIndirectExW", narrow pure(making) calls::create_font_indirect_ex_w),
    api!(Gdi32, "CreateFontIndirectW", pure(making) calls::create_font_indirect_w),
    api!(Gdi32, "CreateFontA", narrow pure(making) calls::create_font_a),
    api!(Gdi32, "CreateFontW", pure(making) calls::create_font_w),
    api!(Gdi32, "AddFontMemResourceEx", add_font_mem_resource_ex),
    api!(Gdi32, "RemoveFontMemResourceEx", remove_font_mem_resource_ex),
];

use sake_gdi32_core::baseunits::{Overhang, base_across, total};
use sake_gdi32_core::faces::{Field, kept_face};
pub use sake_gdi32_core::logfont::{Bound, FACE_LEN, Font, Glyphs, LOGFONT_LEN, before_nul};
use sake_gdi32_core::logfont::Plain;
use sake_gdi32_core::logfont::written::{self, WIDE_RECORD_LEN};
use sake_gdi32_core::logfont::calls::{self, Fonts, Making};

/// 論理フォント `font` の名前 (既定の ANSI コードページ `code_page` のバイト) の対応づく実体: 名前 (ASCII の範囲で大文字と小文字を
/// 区別しない) の一致する登録したメモリのフォント、無ければ機械のフォントの面 ([`super::system::find`]、機械に無い名前の代わりの面も)。
///
/// # 契約
/// - 後: 一致する登録があればその添字、無ければ一致する機械のフォントの面、無ければ名前の一致するビットマップの書体、どれも無ければ `Nothing` @test(sake::guests gdifont::the_default_host_matches_windows) @test(the_pgothic_dialog_font_has_measured_base_units)
pub(crate) fn bind(gdi: &Gdi, font: &Font, code_page: CodePage) -> Bound {
    let want: Vec<u16> = before_nul(font.face()).iter().map(|byte| u16::from(byte.to_ascii_lowercase())).collect();
    for registered in &gdi.memfonts {
        let have: Vec<u16> = before_nul(&registered.ttf.family).iter().map(|&unit| if (0x41..=0x5A).contains(&unit) { unit | 0x20 } else { unit }).collect();
        if !have.is_empty() && have == want {
            return Bound::Memory(registered.id);
        }
    }
    if super::sansserif::is_named(font.face(), code_page) {
        return Bound::Raster;
    }
    super::system::find(&gdi.system, font.face(), font.asked(), code_page).map(Bound::System).absent(Absent::NotFound, Bound::Nothing)
}

/// 論理フォントを作る関数の借りる状態。
fn making<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Making<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (gdi, _, _, env) = ctx.layers();
    Making { table: gdi, guest: sake::win::step::Guest::new(env, process), code_page }
}

impl Fonts for Gdi {
    fn bind(&self, font: &Font, code_page: CodePage) -> Bound {
        bind(self, font, code_page)
    }

    fn add_font(&mut self, font: Font) -> Option<Hgdi> {
        self.insert(Object::Font(Box::new(font), Life::Live))
    }
}

/// GetObjectA・GetObjectW のフォント ([`logfont`])。
///
/// # 契約
/// - 拒む: A の全体・形・文字集合の名前を ANSI にできないか、書けない出力先なら `End`
/// - 後: 出力先が NULL なら大きさによらず A は 60、W は 92。大きさ 0 は何も書かずに 0。A は [`written::narrow_writes`]、W は ENUMLOGFONTEXDVW を大きさの分まで (356 まで) 書いて、書いた大きさを返す (最後のエラーは変えない) @test(sake::guests objectw::the_default_host_matches_windows) @test(sake::translated guest::stock::the_translated_run_matches_windows) @test(sake::translated guest::fonts::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Form, &Font, u32, u32) -> Result<Reply, End>)]
pub(crate) fn font_object(ctx: &mut Ctx<'_, '_, Gdi>, form: Form, font: &Font, size: u32, out: u32) -> Result<Reply, End> {
    let api = form.api();
    if out == 0 {
        return Ok(Reply::Return(form.logfont_len()));
    }
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    let code_page = ctx.core().code_page;
    let written = font.written().copied().absent_with(Absent::Unset, || written::narrow_made(font.face(), code_page));
    let (writes, answer) = match form {
        Form::Ansi => written::narrow_writes(*font.header(), font.face(), &written, size, code_page).map_err(|case| unsupported(api, case))?,
        Form::Wide => {
            let len = size.min(WIDE_RECORD_LEN);
            (vec![(0, written.record(*font.header()).into_iter().zip(0..len).map(|(byte, _)| byte).collect())], len)
        }
    };
    for (at, bytes) in writes {
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(Field { base: out, offset: at }.address()), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    }
    Ok(Reply::Return(answer))
}

/// GDI の AddFontMemResourceEx: メモリにあるフォントを登録する。
///
/// 実機で測った規則 (guest/gdifont.golden): NULL か大きさ 0 なら NULL。登録できればハンドルと、
/// 数の出力先にフォントの数 (cp932 のカバレッジがなければ 1、あれば charset つきの face を数えて 2)。同じフォントを重ねて登録できる (外すのは登録の数だけ要る)。
///
/// # 契約
/// - 前: `font` に大きさの分だけゲストのメモリがある
/// - 拒む: 読めないフォントのバイト列、TrueType でないか読めない表、複合のグリフのあるフォント、NULL の数の出力先、書けない出力先なら `End`
/// - 後: NULL か大きさ 0 なら NULL。他は登録してハンドルを返し、数にフォントの数 (cp932 のカバレッジがなければ 1、あれば 2) を書く。最後のエラーは変えない @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, DataLength, Reserved, Va)) -> Result<Reply, End>)]
fn add_font_mem_resource_ex(ctx: &mut Ctx<'_, '_, Gdi>, (font, size, _reserved, count): (Va, DataLength, Reserved, Va)) -> Result<Reply, End> {
    const API: &str = "AddFontMemResourceEx";
    if font.get() == 0 || size.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let len = sake::guest::host_len(size.0);
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), font, len).or_unsupported(API, Gdi32Case::UnreadableFontBytes)?;
    let parsed = crate::text::ttf::parse(&bytes).ok_or(unsupported(API, Gdi32Case::UnreadableTrueTypeFont))?;
    if count.get() == 0 {
        return Err(unsupported(API, Gdi32Case::NullCountOut));
    }
    let count_value = face_count(&parsed);
    let handle = ctx.dll_mut().register(Source::Memory, parsed, &bytes);
    abi::write_bytes(ctx.core().process, ctx.env(), count, &count_value.to_le_bytes()).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(handle))
}

/// GDI の RemoveFontMemResourceEx: 登録したフォントを外す。重ねた登録はその数だけ外すまで残る。
///
/// # 契約
/// - 後: 登録のあるハンドルなら外して TRUE。無ければ FALSE。最後のエラーは変えない @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — なし
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi,)) -> Result<Reply, End>)]
fn remove_font_mem_resource_ex(ctx: &mut Ctx<'_, '_, Gdi>, (handle,): (Hgdi,)) -> Result<Reply, End> {
    if let Some(at) = ctx.dll().memfonts.iter().position(|registered| registered.id == handle.0 && registered.source == Source::Memory) {
        ctx.dll_mut().memfonts.remove(at);
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(FALSE))
}

/// ダイアログの基準の単位を決める英字 (GetTextExtentPoint の幅を 26 で割って半分上に丸める)。
const LETTERS: &[u8; 52] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// 書体の基準の単位を決められない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseUnitsError {
    /// 生きたフォントのハンドルでない。
    NotFont,
    /// メモリのフォント (AddFontMemResourceEx) にも機械のフォントの面にも名前で結びつかない書体。
    Unbound,
    /// 機械のフォントの面の寸法を引けない ([`super::system::SystemError`])。
    System(super::system::SystemError),
    /// 大きさか幅が決まらない。
    Unsized,
}

impl Gdi {
    /// ダイアログのテンプレートの書体 (DS_SETFONT) のフォントを作る: CreateFontA (高さ `height`、太さ `weight` (古い DLGTEMPLATE は太さを持たず `None` で、400)、
    /// 文字集合 [`super::system::dialog_charset`]、他の欄は 0、名前 `face`) と同じ。Windows 実機 (guest/dialog.golden の font.*・guest/fontsubst.ja-golden の dialog.*)。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 高さ `height`・太さ `weight`・名前 `face` (31 バイトまで、既定の ANSI コードページ `code_page`) の新しいフォントのハンドル。同じ名前のメモリのフォントか機械のフォントの面があればそれに結び、lfPitchAndFamily は [`super::system::dialog_pitch`]。無ければ結ばない @test(sake::guests dialog::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, i32, Option<u16>, &[u8], CodePage) -> Option<Hgdi>)]
    pub fn dialog_font(&mut self, height: i32, weight: Option<u16>, face: &[u8], code_page: CodePage) -> Option<Hgdi> {
        self.named_font(height, weight, face, code_page, (super::system::dialog_charset(code_page), 0))
    }

    /// MessageBox の書体のフォント: 欧米版の Windows の非クライアントの寸法の書体 Segoe UI (太さ 400、DEFAULT_CHARSET、CLEARTYPE_QUALITY)。
    /// Windows 実機 guest/msgbox.golden の子の WM_GETFONT。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 高さ `height` の新しいフォントのハンドル @test(sake::guests msgbox::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, i32, CodePage) -> Option<Hgdi>)]
    pub fn message_font(&mut self, height: i32, code_page: CodePage) -> Option<Hgdi> {
        const DEFAULT_CHARSET: u8 = 1;
        const CLEARTYPE_QUALITY: u8 = 5;
        let handle = self.named_font(height, Some(400), b"Segoe UI", code_page, (DEFAULT_CHARSET, CLEARTYPE_QUALITY))?;
        if let Some(Object::Font(font, _)) = self.get_mut(handle) {
            font.glyphs = Glyphs::MessageBox;
        }
        Some(handle)
    }

    /// 名前 `face` の、文字集合と画質が `(charset, quality)` のフォント ([`Gdi::dialog_font`] と [`Gdi::message_font`])。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 新しいフォントのハンドル @test(sake::guests dialog::the_default_host_matches_windows)
    fn named_font(&mut self, height: i32, weight: Option<u16>, face: &[u8], code_page: CodePage, (charset, quality): (u8, u8)) -> Option<Hgdi> {
        let kept = kept_face(face);
        let mut font = Font::named(Plain { height, weight: u32::from(weight.absent(Absent::Omitted, 400)), charset, quality, face: kept });
        font.bound = match bind(self, &font, code_page) {
            // 名前の無い書体のダイアログは、選んだ面ではなく System を使う (Windows 実機 guest/fontsubst.c の無い書体のダイアログ)。
            Bound::System(face) if face.choice == Choice::Mapped => Bound::Nothing,
            bound @ (Bound::System(_) | Bound::Memory(_) | Bound::Raster | Bound::Nothing) => bound,
        };
        if let Bound::System(face) = font.bound {
            let fixed = self.system.get(face.file)?.faces.get(face.face)?.fixed_pitch;
            font.set_pitch_and_family(super::system::dialog_pitch(face.choice, code_page, weight.is_some(), fixed));
        }
        self.insert(Object::Font(Box::new(font), Life::Live))
    }

    /// 論理フォント `font` (0 なら DC を作ったときのフォント SYSTEM_FONT) の LOGFONTA。
    ///
    /// # 契約
    /// - 拒む: 生きたフォントでなければ `None`
    /// - 後: [`Font::logfont`] のバイト @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests japan::sfxrich::the_japanese_host_matches_windows)
    #[must_use]
    pub fn logfont_of(&self, font: Hgdi) -> Option<[u8; 60]> {
        let font = if font.0 == 0 { self.stock(crate::SYSTEM_FONT)? } else { font };
        match self.get(font) {
            Some(Object::Font(logical, Life::Live)) => Some(logical.logfont()),
            _ => None,
        }
    }

    /// フォント `font` の基準の単位 (平均の幅, 高さ): 幅は 52 の英字の幅を 26 で割って 1 を足し 2 で割った数、高さは
    /// tmHeight (Windows 実機 guest/dialog.golden: 英字の幅 303・tmHeight 12 の書体で 6 と 12)。
    ///
    /// # 契約
    /// - 拒む: 生きたフォントでなければ `NotFont`、メモリのフォントにも機械のフォントの面にも結びつかなければ `Unbound`、機械のフォントの寸法を引けなければ `System`、大きさか幅が決まらないか 32 ビットに収まらなければ `Unsized`
    /// - 後: (英字の幅 / 26 + 1) / 2 と tmHeight (機械のフォントは輪郭の送り幅を大きさにした値の和と em の画素の数) @test(sake::guests dialog::the_default_host_matches_windows) @test(the_pgothic_dialog_font_has_measured_base_units)
    pub fn base_units(&self, font: Hgdi) -> Result<(i32, i32), BaseUnitsError> {
        let Some(Object::Font(logical, Life::Live)) = self.get(font) else { return Err(BaseUnitsError::NotFont) };
        let (width, height) = match logical.bound {
            Bound::Nothing | Bound::Raster => return Err(BaseUnitsError::Unbound),
            Bound::Memory(id) => {
                let ttf = self.registered(id).ok_or(BaseUnitsError::Unbound)?;
                let height = super::truetype::metrics(ttf, logical).and_then(|metrics| metrics.first().copied()).ok_or(BaseUnitsError::Unsized)?;
                (super::metrics::measure_memfont(ttf, logical, LETTERS, 0, false).map_err(|_| BaseUnitsError::Unsized)?.width, height)
            }
            Bound::System(face) => {
                let height = super::system::height(&self.system, face, logical).map_err(BaseUnitsError::System)?;
                let mut advances = Vec::with_capacity(LETTERS.len());
                for &letter in LETTERS {
                    advances.push(super::system::advance(&self.system, face, logical, u32::from(letter)).map_err(BaseUnitsError::System)?);
                }
                (total(&advances), i64::from(height))
            }
        };
        let across = base_across(width);
        Ok((i32::try_from(across).map_err(|_| BaseUnitsError::Unsized)?, i32::try_from(height).map_err(|_| BaseUnitsError::Unsized)?))
    }

    /// フォント `font` を選んだ Edit の、文字の左の余白 (画素)。
    ///
    /// Windows (guest/dxmenu.golden と guest/dxmenuja.golden の pixels): 文字の枠の左へはみ出す字の無い面 (hhea の minLeftSideBearing が
    /// 0 以上) は 0、はみ出す面は基準の単位の幅の半分。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::base_units`] の拒むもの、はみ出しが基準の単位の幅の半分より小さいか、hhea の無い面 (測っていない) なら `Unsized`
    /// - 後: 上の余白 @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
    pub fn edit_margin(&self, font: Hgdi) -> Result<i32, BaseUnitsError> {
        let Some(Object::Font(logical, Life::Live)) = self.get(font) else { return Err(BaseUnitsError::NotFont) };
        let (bearing, upm) = match logical.bound {
            Bound::Nothing | Bound::Raster => return Err(BaseUnitsError::Unbound),
            Bound::Memory(id) => {
                let ttf = self.registered(id).ok_or(BaseUnitsError::Unbound)?;
                (ttf.left_bearing.ok_or(BaseUnitsError::Unsized)?, ttf.upm)
            }
            Bound::System(at) => {
                let face = self.system.get(at.file).and_then(|file| file.faces.get(at.face)).ok_or(BaseUnitsError::Unbound)?;
                (face.left_bearing, face.upm)
            }
        };
        if bearing >= 0 {
            return Ok(0);
        }
        let across = self.base_units(font)?.0;
        let ppem = logical.effective_height().unsigned_abs();
        let over = sake_gdi32_core::scaling::Em { ppem, upm }.unsigned(u32::from(bearing.unsigned_abs())).ok_or(BaseUnitsError::Unsized)?;
        Overhang { over, across }.margin().ok_or(BaseUnitsError::Unsized)
    }

    /// フォント `font` を選んだ、コンボボックスの外の縁の無い一行の Edit の、左と右の余白 (画素)。
    ///
    /// Windows (guest/editline.golden の margins): 文字集合が SHIFTJIS_CHARSET のフォントは、大きさによらず左 1、右 0。
    ///
    /// # 契約
    /// - 拒む: フォントでなければ `NotFont`、他の文字集合 (字の形で変わり、測っていない) なら `Unsized`
    /// - 後: 上の余白 @test(sake::guests editline::the_default_host_matches_windows)
    pub fn borderless_edit_margins(&self, font: Hgdi) -> Result<(i32, i32), BaseUnitsError> {
        /// SHIFTJIS_CHARSET。
        const SHIFTJIS: u8 = 128;
        let Some(Object::Font(logical, Life::Live)) = self.get(font) else { return Err(BaseUnitsError::NotFont) };
        if logical.charset() == SHIFTJIS { Ok((1, 0)) } else { Err(BaseUnitsError::Unsized) }
    }

}

/// 登録したフォントの出どころ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// AddFontMemResourceEx (ハンドルで外す)。
    Memory,
    /// AddFontResource・AddFontResourceEx のファイル (道筋と登録の範囲が同じもので外す)。
    File(sake::host::FoldedPath, Scope),
}

/// ファイルのフォントの登録の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Scope {
    /// 旗が 0 (AddFontResource): システム全体の登録。
    Public,
    /// FR_PRIVATE: このプロセスだけの登録。
    Private,
}

/// 登録したフォント。
#[derive(Debug, Save)]
pub struct Registered {
    /// 登録の番号 (メモリのフォントのハンドル)。
    pub id: u32,
    /// 出どころ。
    pub source: Source,
    /// 読んだフォント。
    pub ttf: super::ttf::Ttf,
    /// 中身 (GetFontData が表のまま答える)。
    pub(super) bytes: std::rc::Rc<[u8]>,
}

/// 登録の数え方: OS/2 に cp932 のカバレッジのあるフォントは文字集合つきの面が別に数えられて 2、他は 1
/// (Windows 実機 guest/gdifont.golden の mf.count、guest/fontfilew.ja-golden の add)。
///
/// # 契約
/// - 後: cp932 のカバレッジがあれば 2、なければ 1 @test(sake::guests gdifont::the_default_host_matches_windows) @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows)
pub(crate) fn face_count(ttf: &super::ttf::Ttf) -> u32 {
    if ttf.os2.is_some_and(|os2| os2.cp932) { 2 } else { 1 }
}

impl Gdi {
    /// 中身が `bytes` のフォント `ttf` を出どころ `source` で登録し、登録の番号を返す。
    ///
    /// # 契約
    /// - 後: 次の番号で最後に足して、その番号を返す (番号は 1 始まりで減らない) @test(sake::guests gdifont::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Source, super::ttf::Ttf, &[u8]) -> u32)]
    pub(crate) fn register(&mut self, source: Source, ttf: super::ttf::Ttf, bytes: &[u8]) -> u32 {
        let id = self.next_memfont;
        self.next_memfont = self.next_memfont.wrapping_add(1);
        self.memfonts.push(Registered { id, source, ttf, bytes: bytes.into() });
        id
    }

    /// 登録の番号 `id` のフォント。
    ///
    /// # 契約
    /// - 拒む: 外したか無い番号なら `None`
    /// - 後: 外していない登録ならそのフォント、なければ `None` @test(sake::guests gdifont::the_default_host_matches_windows)
    pub(crate) fn registered(&self, id: u32) -> Option<&super::ttf::Ttf> {
        self.registration(id).map(|registered| &registered.ttf)
    }

    /// 登録の番号 `id` の登録。
    ///
    /// # 契約
    /// - 拒む: 外したか無い番号なら `None`
    /// - 後: 外していない登録ならその登録 @test(sake::guests texttable::the_default_host_matches_windows)
    pub(super) fn registration(&self, id: u32) -> Option<&Registered> {
        self.memfonts.iter().find(|registered| registered.id == id)
    }
}
pub mod held;

#[cfg(test)]
mod name_tests {
    use super::before_nul;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// 名前は最初の NUL の前までで、NUL を含まず、欄の始まりと一致する。
        #[test]
        fn the_name_stops_at_the_first_nul(units in prop::collection::vec(0u8..4, 0..16)) {
            let name = before_nul(&units);
            prop_assert!(!name.contains(&0));
            prop_assert!(units.starts_with(name));
            prop_assert!(name.len() == units.len() || units.get(name.len()) == Some(&0));
        }
    }
}
