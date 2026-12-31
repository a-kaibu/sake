//! 登録したフォント (AddFontMemResourceEx・AddFontResource・AddFontResourceEx) と、メモリのフォントの登録と解除。
//!
//! 実機で測った規則 (guest/gdifont.golden・guest/fontfilew.ja-golden)。同じフォントを重ねて登録でき、外すのは登録の数だけ要る。

#[cfg(test)]
pub(crate) mod tests;

use std::rc::Rc;

use sake_font::ttf::{self, Ttf};
use sake_host::FoldedPath;
use sake_save::Save;
use sake_winapi::args::{DataLength, Reserved};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 登録したフォントの出どころ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// AddFontMemResourceEx (ハンドルで外す)。
    Memory,
    /// AddFontResource・AddFontResourceEx のファイル (道筋と登録の範囲が同じもので外す)。
    File(FoldedPath, Scope),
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
    pub ttf: Ttf,
    /// 中身 (GetFontData が表のまま答える)。
    pub bytes: Rc<[u8]>,
}

/// 登録の数え方: OS/2 に cp932 のカバレッジのあるフォントは文字集合つきの面が別に数えられて 2、他は 1
/// (Windows 実機 guest/gdifont.golden の mf.count、guest/fontfilew.ja-golden の add)。
#[must_use]
pub fn face_count(ttf: &Ttf) -> u32 {
    if ttf.os2.is_some_and(|os2| os2.cp932) { 2 } else { 1 }
}

/// 登録したフォント (登録の順) と、次の登録の番号 (1 始まりで減らない)。
#[derive(Debug, Save)]
pub struct Registry {
    fonts: Vec<Registered>,
    next: u32,
}

impl Default for Registry {
    fn default() -> Self {
        Registry { fonts: Vec::new(), next: 1 }
    }
}

impl Registry {
    /// 中身が `bytes` のフォント `ttf` を出どころ `source` で最後に足し、登録の番号を返す。
    pub fn register(&mut self, source: Source, ttf: Ttf, bytes: &[u8]) -> u32 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.fonts.push(Registered { id, source, ttf, bytes: bytes.into() });
        id
    }

    /// 登録の番号 `id` の登録。外したか無い番号なら `None`。
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Registered> {
        self.fonts.iter().find(|registered| registered.id == id)
    }

    /// 登録の順の登録。
    pub fn iter(&self) -> std::slice::Iter<'_, Registered> {
        self.fonts.iter()
    }

    /// `matches` に合う最初の登録を外す。あれば真。
    fn remove_first(&mut self, matches: impl Fn(&Registered) -> bool) -> bool {
        let Some(at) = self.fonts.iter().position(matches) else {
            return false;
        };
        self.fonts.remove(at);
        true
    }

    /// 出どころが `source` の最初の登録を外す。あれば真。
    pub fn remove_source(&mut self, source: &Source) -> bool {
        self.remove_first(|registered| registered.source == *source)
    }
}

impl<'a> IntoIterator for &'a Registry {
    type Item = &'a Registered;
    type IntoIter = std::slice::Iter<'a, Registered>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// メモリのフォントの関数の借りるもの。
pub struct Registering<'a> {
    /// 登録したフォント。
    pub registry: &'a mut Registry,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `AddFontMemResourceEx`: NULL か大きさ 0 なら NULL (最後のエラーは変えない)。他は登録してハンドルを返し、数の出力先に
/// [`face_count`] を書く。
///
/// # Errors
///
/// 読めないフォントのバイト列、TrueType でないか読めない表、複合のグリフのあるフォント、NULL の数の出力先、書けない出力先。
pub fn add_font_mem_resource_ex(mut lent: Registering<'_>, (font, size, _reserved, count): (Va, DataLength, Reserved, Va)) -> Result<Answer, Halt> {
    if font.get() == 0 || size.0 == 0 {
        return Ok(Answer::new(0));
    }
    let len = sake_num::host_len(size.0);
    let bytes = lent.guest.read_vec(font, len).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableFontBytes))?;
    let parsed = ttf::parse(&bytes).ok_or(refused(Gdi32Case::UnreadableTrueTypeFont))?;
    if count.get() == 0 {
        return Err(refused(Gdi32Case::NullCountOut));
    }
    let faces = face_count(&parsed);
    let handle = lent.registry.register(Source::Memory, parsed, &bytes);
    lent.guest.write(count, &faces.to_le_bytes()).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnwritableOut))?;
    Ok(Answer::new(handle))
}

/// `RemoveFontMemResourceEx`: メモリのフォントの登録があるハンドルなら外して TRUE、無ければ FALSE (最後のエラーは変えない)。
///
/// # Errors
///
/// なし。
pub fn remove_font_mem_resource_ex(lent: Registering<'_>, (handle,): (Hgdi,)) -> Result<Answer, Halt> {
    let removed = lent.registry.remove_first(|registered| registered.id == handle.0 && registered.source == Source::Memory);
    Ok(Answer::new(if removed { TRUE } else { FALSE }))
}
