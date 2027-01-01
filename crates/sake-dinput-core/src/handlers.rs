//! IDirectInput と装置の方法。ゲストのメモリと DirectInput の状態を借り、user32 の入力の状態は [`Desk`] を通して読む。

use kome::ObjectId;
use sake_input_core::dinput::custom::{self, Custom};
use sake_input_core::dinput::edition::Api as Abi;
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::queue::{Buffer, Feed, Read, Shape};
use sake_user32_core::pointer::Travel;
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::appdata::AppData;
use crate::cases::Dinput8Case;
use crate::device::{DI_OK, Device, Front};
use crate::object::{Face, Edition, Gear, Kind, Objects};

pub mod com;
pub mod data;
pub mod enumerate;
pub mod factory;
pub mod force;
pub mod format;
pub mod notice;
pub mod property;
pub mod holding;
pub mod reading;
pub mod unknown;
#[cfg(test)]
mod tests;

/// E_POINTER。
pub const E_POINTER: u32 = 0x8000_4003;

/// 借りるたびの [`Desk`] の型 (中断をまたぐ操作は、借りの長さを型に持てない)。
pub trait Desks: 'static {
    /// `'a` の間だけ借りる [`Desk`]。
    type Desk<'a>: Desk;
}

/// 方法の借りる状態。
pub struct View<'a, D> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// IDirectInput と装置。
    pub objects: &'a mut Objects,
    /// 据えた自作のデータの形式の表。
    pub formats: &'a mut Vec<Custom>,
    /// DIPROP_APPDATA で据えた値。
    pub app: &'a mut AppData,
    /// dinput8.dll のどれかの装置を取得したことがあるか。
    pub acquired: &'a mut bool,
    /// 呼んだプログラムの番地の幅。
    pub word: Word,
    /// user32 の入力の状態。
    pub desk: D,
}

/// 出来事の行き先を開くのに要るもの。
#[derive(Debug)]
pub struct Listening {
    /// 出来事の列。
    pub feed: Feed,
    /// 届く出来事の種類。
    pub listener: Listener,
    /// 前面に結び付いた取得の、ウィンドウと、取得したときまでに活性でなくなった回数。
    pub window: Option<(Hwnd, u32)>,
    /// 立てるイベント。
    pub event: Option<ObjectId>,
    /// 排他の取得か (その装置の入力を普通のメッセージにしない)。
    pub exclusive: bool,
}

/// 出来事の行き先が受ける装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listener {
    /// キーボード。
    Keyboard,
    /// dinput.dll のマウス。
    ClassicMouse,
    /// dinput8.dll のマウス。
    Mouse,
}

/// user32 の入力の状態。
pub trait Desk {
    /// 今の前面のウィンドウと、`window` が活性でなくなった回数。
    fn front(&self, window: Option<Hwnd>) -> Front;
    /// 今までに届いた、装置 `gear` のキーの出来事の数。マウスは 0。
    fn events(&self, gear: Gear) -> u64;
    /// 行き先 `feed` が、アプリの生の入力の登録か取り消しで入力を受けなくなったか。
    fn detached(&self, feed: u32) -> bool;
    /// 左・右・中のボタンの状態。
    fn buttons(&self) -> [u8; 3];
    /// `since` 個目の後のキーの出来事だけを見たキーの状態。
    fn keys_since(&self, since: u64) -> [u8; 256];
    /// 行き先 `feed` が数える、今までのマウスの動きの合計。
    fn travel(&self, edition: Edition, feed: u32) -> Travel;
    /// `window` が最後に活性でなくなったときの動きの合計 (ウィンドウが無ければ `None`)。
    fn left(&self, edition: Edition, window: Option<Hwnd>, feed: u32) -> Option<Travel>;
    /// 協調レベルを結び付けられる (親の無い) ウィンドウか。ウィンドウが無ければ `None`。
    fn attachable(&self, hwnd: Hwnd) -> Option<bool>;
    /// 行き先 `feed` の出来事を止める。
    fn stop(&mut self, feed: u32);
    /// 行き先 `feed` の緩衝 (行き先が無ければ `None`)。
    fn buffer(&self, feed: u32) -> Option<Buffer>;
    /// 行き先 `feed` を捨てる。
    fn close(&mut self, feed: u32);
    /// 行き先を開いて番号を返す。
    fn open(&mut self, listening: Listening) -> u32;
    /// 行き先 `feed` の緩衝から多くて `want` 個を読む。`peek` なら残す (行き先が無ければ `None`)。
    fn read(&mut self, feed: u32, want: u32, peek: bool) -> Option<Read>;
    /// ハンドル `handle` のイベント (イベントでなければ `None`)。
    fn event(&self, handle: Handle) -> Option<ObjectId>;
    /// `at` を含む読み込んだイメージの基底 (イメージの中でなければ `None`)。
    fn image_of(&self, at: u32) -> Option<u32>;
}

/// 装置の状態を書き換えられる形で借りる。
///
/// # Errors
///
/// 装置でないポインタは拒む。
pub fn device(objects: &mut Objects, this: u32) -> Result<&mut Device, Halt> {
    crate::object::device(objects, this).ok_or(Halt::Refused(Dinput8Case::NotDevice.into()))
}

/// 装置の世代と種類。
///
/// # Errors
///
/// 装置でないポインタは拒む。
pub fn gear(objects: &Objects, this: u32) -> Result<(Edition, Gear), Halt> {
    match objects.kind(this) {
        Some(Kind::Device(edition, gear, _)) => Ok((edition, gear)),
        Some(Kind::Input(_)) | None => Err(Halt::Refused(Dinput8Case::NotDevice.into())),
    }
}

/// 装置の種類 (データの形式の側の呼び名)。
///
/// # 契約
/// - 後: キーボードとマウスの呼び名 @test(a_gear_has_one_name)
#[must_use]
pub const fn gear_kind(gear: Gear) -> custom::Kind {
    match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    }
}

/// 装置の据えた形式。据えていなければ `None`。
///
/// # Errors
///
/// 自作の形式の番号が表に無ければ内部の障害。
///
/// # 契約
/// - 後: 据えた形式と、自作ならその中身 @test(a_custom_layout_is_read_from_the_table)
pub fn shape(formats: &[Custom], held: Device) -> Result<Option<Shape>, Halt> {
    let Some(layout) = held.format() else { return Ok(None) };
    let custom = match layout {
        Layout::Custom { number, .. } => Some(custom_at(formats, number)?),
        Layout::Keyboard | Layout::Mouse => None,
    };
    Ok(Some(Shape::new(layout, custom)))
}

/// 自作の形式の表の `number` 番。
///
/// # Errors
///
/// 番号が表に無ければ内部の障害。
pub fn custom_at(formats: &[Custom], number: u32) -> Result<Custom, Halt> {
    usize::try_from(number).ok().and_then(|at| formats.get(at).copied()).ok_or(Halt::Broken(sake_core::end::Broken::State("DirectInput のデータの形式の表に番号が無い")))
}

/// `this` の装置の協調レベルに結び付いた前面の様子。
///
/// # Errors
///
/// 装置でないポインタは拒む。
pub fn front<D: Desk>(view: &mut View<'_, D>, this: u32) -> Result<Front, Halt> {
    let window = device(view.objects, this)?.window();
    Ok(view.desk.front(window))
}

/// 装置を作った DLL。
const fn api(edition: Edition) -> Abi {
    match edition {
        Edition::Classic => Abi::Classic,
        Edition::Eight => Abi::Eight,
    }
}

/// 最後のエラーを `error` にして (`None` は変えない) `value` を返す答え。
const fn answer(value: u32, error: Option<WinError>) -> Answer {
    match error {
        Some(error) => Answer::fail(error, value),
        None => Answer::new(value),
    }
}

/// DI_OK の答え。
const fn done() -> Answer {
    Answer::new(DI_OK)
}

/// ポインタ `this` の文字の面 (W でなければ A)。
///
/// # 契約
/// - 後: `this` が W の面のポインタなら W、他は A @test(an_interface_is_one_pointer_per_face)
#[must_use]
pub fn same_face(objects: &Objects, this: u32) -> Face {
    if objects.face(this, Face::Wide) == Some(this) { Face::Wide } else { Face::Ansi }
}
