//! 画面と入力を受け持つ DLL (user32 と gdi32) の口。
//!
//! 土台は user32 と gdi32 の型を知らない。知るのは、実行の節目に頼むこと ([`Gui`]) だけで、状態は葉の DLL の状態と同じく、実行を組み立てる側
//! ([`super::leaf::Leaves`]) が持つ。処理の関数は、自分の DLL の下にあるもの ([`Beneath`]) として借りる。

use core::any::Any;

use kome::{Instant, ProcessId, ThreadId};
use sake_font::sysface::FontFile;
use sake_scene::Scene;

use super::api::Dll;
use super::ctx::Within;
use super::{Env, Windows};
use crate::end::{End, Unsupported};
use crate::host::InputEvent;
use crate::run::{FontList, MachineFont, Options};

/// 画面と入力の状態の全て。
pub trait Gui {
    /// 動いているプロセス `process` の、`dll` の処理の関数が借りる状態。画面の DLL でなければ `None`。
    fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any>;

    /// 実行の始め。機械のフォント `fonts` を読み、画面を `options` の大きさにする。
    ///
    /// # Errors
    ///
    /// 読めないフォントのファイルがある。
    fn start(&mut self, fonts: &[MachineFont<'_>], list: FontList, options: &Options) -> Result<(), End>;

    /// 今の画面の木 (見える最上位のウィンドウから)。面の遅らせた塗りを済ませるほかは、何も変えない。
    fn scene(&mut self) -> Scene;

    /// 使っている機械のフォント。
    fn machine_fonts(&self) -> &[FontFile];

    /// 互換層へ入る。互換層の処理がメッセージを増やしうるので、ゲストへ見せた「列が空」の印を全て消す。
    ///
    /// # Errors
    ///
    /// 印を消すスレッド環境へ書けない。
    fn entered(&mut self, win: &Windows, env: &mut Env<'_>) -> Result<(), End>;

    /// kome の時刻が進んだ。期限の来たタイマのあるスレッドの「列が空」の印を消す。
    ///
    /// # Errors
    ///
    /// 印を消すスレッド環境へ書けない。
    fn clock_reached(&mut self, win: &Windows, env: &mut Env<'_>) -> Result<(), End>;

    /// 入力の機器の出来事を処理する。
    ///
    /// # Errors
    ///
    /// 出来事を届けられない。
    fn input(&mut self, win: &Windows, env: &mut Env<'_>, event: InputEvent) -> Result<(), End>;

    /// 動いているプロセスのスレッド `thread` が終わった。`alive` はプロセスが生きているか。
    ///
    /// # Errors
    ///
    /// 持っていた物を返せない。
    fn thread_exited(&mut self, win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End>;

    /// 終わったプロセス `process` の、プロセスごとの状態を捨てる。
    fn forget(&mut self, process: ProcessId);

    /// 動いた部品の位置を知らせ、画面の書き換えの時刻が来ていれば、前に見せてから描いた面を全てホストへ見せる。
    fn refresh(&mut self, env: &mut Env<'_>);

    /// 見せていない面を次に見せる時刻。無ければ `None`。
    fn next_refresh(&self) -> Option<Instant>;

    /// 描いた全ての面を、もう一度ホストへ見せる (保存を開いたホストは、前に見せた画面を受け取っていない)。
    fn show_again(&mut self, env: &mut Env<'_>);
}

/// この周で画面の書き換えを確かめた証。[`refresh`] だけが作り、[`next_refresh`] が使い切るので、書き換えを確かめずに次の出来事を待つ
/// 実行統括はコンパイルできない。
#[must_use = "書き換えを確かめた証は next_refresh に渡す"]
pub(crate) struct Refreshed(());

/// 画面の書き換えを確かめる ([`Gui::refresh`])。
pub(crate) fn refresh(gui: &mut dyn Gui, env: &mut Env<'_>) -> Refreshed {
    gui.refresh(env);
    Refreshed(())
}

/// 次に画面を書き換える時刻 ([`Gui::next_refresh`])。
pub(crate) fn next_refresh(gui: &dyn Gui, Refreshed(()): Refreshed) -> Option<Instant> {
    gui.next_refresh()
}

/// 処理の関数が、自分の DLL の状態のほかに借りる、下の DLL の状態。画面に触れない DLL では [`Within`] (何も無い)。
pub trait Beneath: Sized + 'static {
    /// 動いているプロセス `process` の分を `gui` から借りる。実行に入っていなければ `None`。
    fn lend(gui: &mut dyn Gui, process: ProcessId) -> Option<&mut Self>;
}

impl Beneath for Within {
    fn lend(_: &mut dyn Gui, _: ProcessId) -> Option<&mut Within> {
        Some(&mut [])
    }
}

/// 点の文字のフォントのファイルか (拡張子 .fon。大文字と小文字は区別しない)。
///
/// # 契約
/// - 後: 名前が .fon で終われば真 @test(the_stock_raster_files_are_read)
#[must_use]
pub fn is_raster(font: &MachineFont<'_>) -> bool {
    font.name.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("fon"))
}

/// 実行に添えた機械のフォント `fonts` の、面を持つファイル。
///
/// # 契約
/// - 拒む: 読めないファイルがあれば `Unsupported::MachineFont` (ファイルの名前)
/// - 後: 点の文字のファイル ([`is_raster`]) を除く、与えた順のファイルの面 @test(the_pgothic_dialog_font_has_measured_base_units) @test(sake::saves a_missing_file_or_font_refuses_the_save)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub fn machine_fonts(fonts: &[MachineFont<'_>]) -> Result<Vec<FontFile>, End> {
    let mut files = Vec::new();
    for font in fonts.iter().filter(|font| !is_raster(font)) {
        let file = FontFile::parse(font.bytes).ok_or_else(|| End::Unsupported(Unsupported::MachineFont(font.name.to_owned())))?;
        files.push(FontFile { machine: Some(font.name.to_owned()), ..file });
    }
    Ok(files)
}
