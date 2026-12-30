//! ゲストの作った源からのビットマップ: 今すぐ写す CreateBitmapFromSource と CreateBitmapFromSourceRect と、初めて使う
//! ときに全て写すビットマップ (CreateBitmapFromSource の 1 の作り方)。ゲストの方法の呼び出し、ブロックの確保、物を作ることは
//! 殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicguestbmp.golden・guest/wiclazy.golden・guest/wicview.golden) で測った。
//! - 聞く順は GetPixelFormat、QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetSize、(矩形なら) もう一度 GetSize、
//!   GetPixelFormat、GetResolution、(索引の形式なら) CopyPalette、CopyPixels。
//! - 画素の形式は二度目の GetPixelFormat の答え、大きさと矩形の切り方は一度目の GetSize の答え。
//! - 写しは、ビットマップのブロックへの一回の CopyPixels。源の参照は増やさない。
//! - 1 の作り方は、作るときに GetPixelFormat だけを聞き、源の参照を一つ持つ。CopyPixels・Lock・CopyPalette・SetPalette・
//!   SetResolution が、初めに源を今写す作り方と同じ順で聞いて全て写し、源を離してから、ふつうのビットマップとして同じ方法を行う。
//!   写しの途中で源が断れば、その HRESULT を返して写していない物のまま残り、次に使うときにもう一度写す。

use sake_core::end::Broken;
use sake_num::guid;
use sake_winapi::step::{Answer, Halt, Step};

use crate::answering::{Stop, stepped};
use crate::guestly::{failed, called};
pub use crate::object::calls::State;

mod asking;
mod copying;
#[cfg(test)]
mod tests;
mod types;

pub use types::{Chosen, Copying, Fill, Next, Part, Start, Supplied, Use, Wanted};

/// IUnknown の QueryInterface。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// GetSize。
const GET_SIZE: u32 = 3;
/// GetPixelFormat。
const GET_PIXEL_FORMAT: u32 = 4;
/// GetResolution。
const GET_RESOLUTION: u32 = 5;
/// CopyPalette。
const COPY_PALETTE: u32 = 6;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543_696A_BC8D_46B0_5F81_8D95_7289_72BE);

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Stop>;

/// 源に聞き始める。
///
/// # 契約
/// - 前: 工場と出力先と源は確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 全体や矩形の作り方は GetPixelFormat の呼び出し。写していないビットマップを写すときは変換の元のインターフェイスを尋ねる @test(sake_windowscodecs_core::making::tests::a_guest_source_is_asked_in_order)
pub fn start(mut state: State<'_>, start: Start) -> Result<Step<Wanted, Next>, Halt> {
    stepped(match start.part {
        types::Part::Fill(_) => asking::converting(&mut state, start),
        types::Part::Whole(_) | types::Part::Cut { .. } => asking::formatted(&mut state, start.source, Next::Format(start)),
    })
}

/// 頼みが済んだ後。
///
/// # 契約
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の頼みか、作る方法の答え @test(sake_windowscodecs_core::making::tests::a_guest_source_is_asked_in_order) @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wiclazy::the_default_host_matches_windows)
pub fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
    stepped(match supplied {
        Supplied::Returned(returned) => asking::returned(&mut state, next, &returned),
        Supplied::Placed(placed) => copying::placed(&mut state, next, placed),
        Supplied::Made(made) => copying::made(&mut state, next, made),
        Supplied::Done => copying::released(&mut state, next),
    })
}

/// 頼みと違う答え。
fn misplaced() -> Stop {
    Halt::Broken(Broken::State("ビットマップを作る頼みと違う答えが届いた")).into()
}

/// 答え `value` で終える。
const fn done(value: u32) -> Step<Wanted, Next> {
    Step::Done(Answer::new(value))
}
