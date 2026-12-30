//! 描く一枚の方法 (BeginDraw、Flush、EndDraw)。画素にする・見せる・持つ物を返すのはホストへ頼み、WIC のビットマップの
//! 描画先は、ビットマップのロックの画素を読み書きする。

use sake_save::Save;
use sake_vector::image::Image;
use sake_vector::scene::{Fault, WRONG_STATE};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned, Slot};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use crate::canvases::clips::Targets;
use crate::canvases::{Place, Target};
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::handing::Counted;
use crate::wictarget::{self, Beginning, Held};

mod beginning;
mod copying;
mod ending;
#[cfg(test)]
mod tests;

pub use beginning::BeginDraw;
pub use copying::{CopyFromRenderTarget, Snapshot, Snapshots, Taking};
pub use ending::{EndDraw, Flush};

/// D2DERR_RECREATE_TARGET。
pub const RECREATE_TARGET: u32 = 0x8899_000C;

/// 描画先と、描いた画素。
pub trait Frames: Targets {
    /// 番地 `bitmap` のビットマップの画素。
    fn picture(&mut self, bitmap: u32) -> Option<&mut Image>;
}

/// 描く一枚の方法の借りる状態。
pub struct Framing<'a> {
    /// 描画先と画素。
    pub frames: &'a mut dyn Frames,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ホストへの頼み。`Call` の他の答えは空。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// 描画先の溜めた命令を画素にする。
    Settle(u32),
    /// 積んだままのレイヤーを閉じる。
    Close(u32),
    /// 使ったレイヤーの大きさを直し、`kept` でなければ持つ参照を返す。
    GiveBack {
        /// 描画先。
        target: u32,
        /// 参照を持ち続けるか。
        kept: bool,
    },
    /// 描いた画素を、ウィンドウか DC へ見せる。
    Present(u32),
    /// 結び付けた DC の画素を写す。
    Load(u32),
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
}

impl Ask for Drawn {
    type Reply = Returned;
}

/// EndDraw の途中で持つ値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ended {
    /// 描画先。
    this: u32,
    /// 印を書く二つの出力先。
    tags_at: [u32; 2],
    /// 答える HRESULT と印。
    code: u32,
    tags: [u32; 4],
    /// 描いている間の EndDraw か。
    drawing: bool,
}

/// 頼みの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Framed {
    /// DC の画素を写した後の描き始め。
    Loaded(u32),
    /// WIC のビットマップの方法の戻りを待つ。
    Locking {
        /// 描画先。
        this: u32,
        /// 戻りを待つ呼び出し。
        step: Beginning,
        /// ロックを取った後に参照を替える描画の設定 (新しい設定、前の設定)。
        params: Option<[u32; 2]>,
    },
    /// 残りの方法を順に呼んでから `answer` を答える。
    Counting {
        /// まだ呼んでいない方法。
        rest: Vec<Counted>,
        /// 答え。
        answer: u32,
    },
    /// Flush の命令を画素にした後。
    Flushing {
        /// 描画先。
        this: u32,
        /// 印を書く二つの出力先。
        tags_at: [u32; 2],
    },
    /// Flush のレイヤーを返した後。
    Tagging(Ended),
    /// EndDraw の命令を画素にした後。
    Ending {
        /// 描画先。
        this: u32,
        /// 印を書く二つの出力先。
        tags_at: [u32; 2],
    },
    /// EndDraw のレイヤーを閉じた後。
    Closed(Ended),
    /// EndDraw のレイヤーを返した後。
    Given(Ended),
    /// EndDraw で見せた後。
    Shown(Ended),
}

type Stepped = Result<Step<Drawn, Framed>, Halt>;

/// 番地 `this` の描画先。
fn target<'a>(framing: &'a mut Framing<'_>, this: u32) -> Result<&'a mut Target, Halt> {
    framing.frames.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 初めの方法を呼ぶ。無ければ `answer` を答える。
fn counting(framing: &mut Framing<'_>, mut rest: Vec<Counted>, answer: u32) -> Stepped {
    if rest.is_empty() {
        return Ok(Step::Done(Answer::new(answer)));
    }
    let Counted { object, add } = rest.remove(0);
    let slot = if add { Slot::ADD_REF } else { Slot::RELEASE };
    let call = Invoke::method(&mut framing.guest, (ComObject(object), Word::Narrow), slot, Vec::new())?;
    Ok(Step::Ask(Drawn::Call(call), Framed::Counting { rest, answer }))
}

/// NULL でない出力先に、二つの印を順にそれぞれ書く。
fn write_tags(guest: &mut Guest<'_>, [first, second]: [u32; 2], [a, b, c, d]: [u32; 4]) -> Result<(), Halt> {
    for (out, tag) in [(first, [a, b]), (second, [c, d])] {
        if out != 0 {
            put(guest, Va::new(out), &tag)?;
        }
    }
    Ok(())
}

/// ビットマップのロック `held` の画素の番地と、画素の写し。
struct Locked<'a> {
    image: &'a mut Image,
    bytes: Vec<u8>,
}

/// 描画先 `this` の画素と、ロック `held` の今の中身。
fn locked<'a>(framing: &'a mut Framing<'_>, this: u32, held: Held) -> Result<Locked<'a>, Halt> {
    let bitmap = target(framing, this)?.place.bitmap().ok_or_else(|| refused(D2d1Case::UnmeasuredTarget))?;
    let image = framing.frames.picture(bitmap).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let length = wictarget::span(image, held.stride).ok_or_else(|| refused(D2d1Case::UnmeasuredSource))?;
    let bytes = framing.guest.read_vec(Va::new(held.data), length)?;
    Ok(Locked { image, bytes })
}
