//! ダイアログの状態と、それを読む MapDialogRect。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::step::{Halves, MessageAnswer};
use sake_winapi::word::Word;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::dialog::{Base, Units, to_pixels};
use crate::stray::{Handles, absent};
use crate::windows::Windows;

/// 番地の幅 `width` のプログラムのメッセージの引数 `value` を、32 ビットで受ける関数へ渡す値。
///
/// 32 ビットのプログラムの引数は 32 ビットなので、上の位が 0 でも符号の広がりでも下の 32 ビットがそのまま引数になる (負の番号
/// GWL_STYLE や 2 GiB を超える番地は上の位が 0 で届く)。x64 のプログラムの引数は符号の広がりだけを収まる値とする。
///
/// # 契約
/// - 後: 元の引数に戻せる値だけを返す @test(a_value_that_fits_32_bits_comes_back)
#[must_use]
pub fn procedure_word(value: u64, width: Word) -> Option<u32> {
    match width {
        Word::Narrow => u32::try_from(value).ok().or_else(|| sign_narrowed(value)),
        Word::Wide => sign_narrowed(value),
    }
}

/// 64 ビットの値が 32 ビットの値を符号で広げたものなら、その 32 ビット。
const fn sign_narrowed(value: u64) -> Option<u32> {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    let high = u32::from_le_bytes([e, f, g, h]);
    let extension = if d & 0x80 == 0 { 0 } else { u32::MAX };
    if high == extension { Some(u32::from_le_bytes([a, b, c, d])) } else { None }
}

/// DWLP_DLGPROC の位置。DWLP_MSGRESULT (0) の次の、番地の幅の語 (Windows 実機 guest/x64dlgproc.golden)。
///
/// # 契約
/// - 後: 32 ビットは 4、x64 は 8 @test(the_procedure_word_follows_the_result)
#[must_use]
pub const fn dlgproc_offset(word: Word) -> usize {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
}

/// ダイアログの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Modal {
    /// テンプレートの書体のフォント (DS_SETFONT)。
    pub font: u32,
    /// 基準の単位 (横、縦)。
    pub units: (i32, i32),
    /// 既定の番号 (`def_chosen` でなければ 0)。押しボタンか DM_SETDEFID が決める。
    pub def_id: u32,
    /// `def_id` を決めたか。
    pub def_chosen: bool,
    /// 見せたときにフォーカスを移す子。
    pub focus: Option<Hwnd>,
    /// EndDialog の値 (まだなら `None`)。
    pub ended: Option<Halves>,
    /// 開くときに止めた持ち主 (EndDialog が動かす)。
    pub owner: Option<Hwnd>,
    /// 開き方。
    pub mode: Mode,
    /// DialogBoxParamW・CreateDialogParamW で作った (ダイアログとテンプレートの子が Unicode の窓)。
    pub wide: bool,
    /// 輪がメッセージを取り出してから、持ち主へ WM_ENTERIDLE を送った。
    pub idle_told: bool,
}

/// ダイアログの開き方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Mode {
    /// DialogBoxParamA・DialogBoxIndirectParamA: EndDialog まで戻らない。
    #[default]
    Modal,
    /// CreateDialogParamA: WM_INITDIALOG の後でウィンドウを返す。
    Modeless,
    /// comctl32 のプロパティシートの輪が回すモーダル。持ち主へ WM_ENTERIDLE を送らず、終わるときに持ち主へ活性を返してから
    /// 持ち主を動かす (guest/sheetowned.golden)。
    Sheet,
}

impl Modal {
    /// EndDialog の値 `value` を覚えた状態 (最後の値が DialogBoxParamA の答え)。
    ///
    /// # 契約
    /// - 後: `ended` が `Some(value)` で、他の欄は同じ (Windows 実機 guest/dialog.golden の end.again と init.result: 二度目の値が答え) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_end_value)
    #[must_use]
    pub const fn ended_with(self, value: MessageAnswer) -> Self {
        Modal { ended: Some(value.halves()), ..self }
    }
}

/// ダイアログの状態を引く。
pub trait Dialogs {
    /// ウィンドウ `hwnd` がダイアログなら、その状態。
    fn modal(&self, hwnd: Hwnd) -> Option<&Modal>;
}

/// MapDialogRect の見るもの。
pub struct Mapping<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドルを知る状態。
    pub handles: &'a dyn Handles,
    /// ダイアログの状態。
    pub dialogs: &'a dyn Dialogs,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `MapDialogRect(dialog, rect)`: RECT の四つを基準の単位で画素にして書く。
///
/// # 契約
/// - 拒む: ダイアログでないウィンドウ ([`User32Case::MapNonDialog`])
/// - 後: 左右は横の、上下は縦の基準の単位で画素にして書き、TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。読み書きできなければ
///   access violation @test(a_rectangle_is_mapped_by_the_base_units) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn map_dialog_rect(mut state: Mapping<'_>, (dialog, rect): (Hwnd, Va)) -> Result<Answer, Halt> {
    if !state.windows.contains_key(&dialog) {
        return match absent(state.handles, dialog) {
            Ok(error) => Ok(Answer::fail(error, 0)),
            Err(case) => Err(Halt::Refused(case.into())),
        };
    }
    let Some(modal) = state.dialogs.modal(dialog) else { return Err(Halt::Refused(User32Case::MapNonDialog.into())) };
    let (across, down) = modal.units;
    let mut fields = [0_i32; 4];
    let given: [u8; 16] = state.guest.read(rect)?;
    for (field, bytes) in fields.iter_mut().zip(given.as_chunks::<4>().0) {
        *field = i32::from_le_bytes(*bytes);
    }
    let [x, y, cx, cy] = fields;
    let mut mapped = [0_u8; 16];
    for (bytes, value) in mapped.as_chunks_mut::<4>().0.iter_mut().zip(to_pixels(Units { x, y, cx, cy }, Base { across, down })) {
        *bytes = value.to_le_bytes();
    }
    state.guest.write(rect, &mapped)?;
    Ok(Answer::new(TRUE))
}
