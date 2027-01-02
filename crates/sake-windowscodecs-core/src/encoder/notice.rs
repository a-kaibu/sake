//! 初めて使うときにだけ変わる、最後のエラー。

use sake_save::Save;
use sake_winapi::error::WinError;

/// 初めて使うときにだけ最後のエラーを変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notice {
    /// エンコーダーを作った。
    Encoder,
    /// 絵を作った。
    Frame,
    /// 画素の形式を決めた。
    Format,
    /// PNG の行を書き始めた。
    Rows,
    /// GIF の行を書き始めた。
    GifRows,
    /// 絵の設定を読み書きした。
    Option,
}

/// これまでに一度は使ったもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Noticed {
    encoder: bool,
    frame: bool,
    format: bool,
    rows: bool,
    gif: bool,
    option: bool,
}

impl Noticed {
    /// `notice` を初めて使うときに最後のエラーにする値。`listed` は部品の表を全て読んだか。
    ///
    /// # 契約
    /// - 後: 二度目からは `None`。エンコーダーと形式は、全てを読んだ後なら初めてでも `None`。絵と GIF の行は 0xCB。PNG の行と絵の設定の読み書きは、全てを読んだ後でも初めてなら 0
    ///   @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencbag::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::only_the_first_use_changes_the_error)
    pub fn first(&mut self, notice: Notice, listed: bool) -> Option<WinError> {
        let (seen, value) = match notice {
            Notice::Encoder => (&mut self.encoder, (!listed).then_some(WinError::code::<0>())),
            Notice::Frame => (&mut self.frame, Some(WinError::code::<0xCB>())),
            Notice::Format => (&mut self.format, (!listed).then_some(WinError::code::<0>())),
            Notice::Rows => (&mut self.rows, Some(WinError::code::<0>())),
            Notice::GifRows => (&mut self.gif, Some(WinError::code::<0xCB>())),
            Notice::Option => (&mut self.option, Some(WinError::code::<0>())),
        };
        if core::mem::replace(seen, true) { None } else { value }
    }
}
