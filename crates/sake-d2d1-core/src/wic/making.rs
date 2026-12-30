//! ID2D1RenderTarget と ID2D1DeviceContext の CreateBitmapFromWicBitmap。
//!
//! 全て Windows 実機 (guest/d2dwic.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Waiting`]) に持つので、どこで保存しても続きから動く。
//! - 記述の点の数の誤りは源を呼ぶ前に、形式の誤りは GetPixelFormat の後に答える。源の解像度は尋ねない。
//! - GetPixelFormat の後、参照を二つ増やし、インターフェイスを二つ尋ねて参照を返し、IWICBitmap ともう一つを尋ねてから、大きさを聞く。
//! - 源が IWICBitmap を答えれば CopyPixels を呼ばず、Lock した画素を写す (GetDataPointer、GetStride、IWICBitmap の Release、ロックの Release の順)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_vector::form::{self, DPI, Format};
use sake_vector::image::Image;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Asked, Options, Source, options};
use crate::Refused;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::answers::hresult;
use crate::made::{Keeping, Maker};

mod steps;
#[cfg(test)]
mod tests;

/// 作っている途中のビットマップ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 描画先。
    target: u32,
    /// 源。
    source: u32,
    /// 出力先。
    out: u32,
    /// 記述の形式と透けの扱い。
    asked: [u32; 2],
    /// 一インチの点の数。
    dots: [Real; 2],
    /// 装置の文脈で作るなら D2D1_BITMAP_OPTIONS。
    options: Option<u32>,
}

/// 源の形式から決まった、作るビットマップ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 源の形式。
    kind: Source,
    /// ビットマップの形式。
    format: Format,
}

/// ロックした源。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lent {
    /// 作るもの。
    job: Job,
    /// 源の形式。
    made: Made,
    /// 大きさ。
    pixels: [u32; 2],
    /// 源の答えた IWICBitmap。
    bitmap: u32,
    /// ロック。
    lock: u32,
}

/// 写し先のブロックへの写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 作るもの。
    job: Job,
    /// 源の形式。
    made: Made,
    /// 大きさ。
    pixels: [u32; 2],
    /// 一行のバイト数。
    stride: u32,
}

/// ロックを返し終えた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Finish {
    /// この失敗を答える。
    Fail(u32),
    /// 写した画素でビットマップを作る。
    Build(Image),
}

/// 頼みの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// 形式を聞いた。
    Format(Job),
    /// 形式の後の `at` 番目の呼び出しをした。
    Probed {
        /// 作るもの。
        job: Job,
        /// 源の形式。
        made: Made,
        /// 呼び出しの番号。
        at: u32,
        /// 源の答えた IWICBitmap (答えなければ 0)。
        bitmap: u32,
    },
    /// 大きさを聞いた。
    Sized {
        /// 作るもの。
        job: Job,
        /// 源の形式。
        made: Made,
        /// 源の答えた IWICBitmap (答えなければ 0)。
        bitmap: u32,
    },
    /// 写し先を頼んだ。大きさは全体のバイト数。
    Allocating(Copying, u32),
    /// 画素を写した。続く数は写し先のブロック。
    Copied(Copying, u32),
    /// 写し先を返した。
    Freed {
        /// 作るもの。
        job: Job,
        /// 次にすること。
        then: Finish,
    },
    /// Lock を呼んだ。
    Locked(Lent),
    /// 画素の番地を聞いた。
    Pointed(Lent),
    /// 行の幅を聞いた。
    Strided {
        /// ロックした源。
        lent: Lent,
        /// 画素の番地。
        data: u32,
    },
    /// IWICBitmap を返した。
    Dropped {
        /// 作るもの。
        job: Job,
        /// ロック (取れなかったら 0)。
        lock: u32,
        /// 次にすること。
        then: Finish,
    },
    /// ロックを返した。
    Unlocked {
        /// 作るもの。
        job: Job,
        /// 次にすること。
        then: Finish,
    },
    /// ビットマップを作った。
    Keeping {
        /// 出力先。
        out: u32,
    },
}

/// 作る途中の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sourcing {
    /// 源の方法を呼ぶ。
    Call(Invoke),
    /// プロセスのヒープから 0 で埋めたブロックを取る。
    Allocate(u32),
    /// ブロックを返す。
    Free(u32),
    /// ビットマップを作る。
    Keep(Keeping),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sourced {
    /// 方法の戻り。
    Returned(Returned),
    /// 取れたブロック。取れなければ `None`。
    Block(Option<u32>),
    /// ブロックを返した。
    Freed,
    /// 作ったビットマップの番地。
    Kept(u32),
}

impl Ask for Sourcing {
    type Reply = Sourced;
}

type Stepped = Result<Step<Sourcing, Waiting>, Halt>;

/// NULL を書いて HRESULT `code` を答える。
fn failed(guest: &mut Guest<'_>, out: u32, code: u32) -> Stepped {
    put(guest, Va::new(out), &[0])?;
    Ok(Step::Done(Answer::new(code)))
}

/// NULL を書いて、作れない理由の HRESULT を答える。
fn turned_down(guest: &mut Guest<'_>, out: u32, why: Refused) -> Stepped {
    let code = hresult(why)?;
    failed(guest, out, code)
}

/// 描画先の点の数。
fn target_dots(maker: &Maker<'_>, this: u32) -> Result<[Real; 2], Halt> {
    maker.resources.target_dots(this).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 点の数を決めて、源の形式を聞く。`job.dots` は描画先の点の数、`described` は記述の点の数で、記述が無ければ `None`。
fn ask_format(guest: &mut Guest<'_>, job: Job, described: Option<[u32; 2]>) -> Stepped {
    let default = if described.is_none() { [DPI; 2] } else { job.dots };
    let across_down = described.absent(Absent::Omitted, [0; 2]);
    let Some(dots) = form::dots(across_down.map(Real::from_bits), default) else {
        return turned_down(guest, job.out, Refused::Argument);
    };
    steps::calls(guest, steps::Call::Format(job.source), Waiting::Format(Job { dots, ..job }))
}

/// ID2D1RenderTarget::CreateBitmapFromWicBitmap。
pub struct CreateBitmapFromWicBitmap;

impl Operation for CreateBitmapFromWicBitmap {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Sourcing;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の出力先
    /// - 後: 点の数の誤りは NULL を書いた E_INVALIDARG。他は源の形式を聞く @test(sake_d2d1_core::wic::making::tests::a_locked_source_becomes_a_bitmap) @test(sake::guests d2dwic::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, source, properties, out): Self::Args) -> Stepped {
        let dots = target_dots(&maker, this.0)?;
        given(&[out])?;
        let [format, alpha, across, down] = if properties.get() == 0 { [0; 4] } else { words::<4>(&mut maker.guest, properties)? };
        let described = (properties.get() != 0).then_some([across, down]);
        let job = Job { target: this.0, source: source.0, out: out.get(), asked: [format, alpha], dots, options: None };
        ask_format(&mut maker.guest, job, described)
    }

    /// # 契約
    /// - 拒む: 測っていない源の答えと、大き過ぎるビットマップ
    /// - 後: 実機の順の次の頼みか、作ったビットマップの番地を書いて S_OK @test(sake_d2d1_core::wic::making::tests::a_locked_source_becomes_a_bitmap)
    fn resume(maker: Maker<'_>, next: Waiting, reply: Sourced) -> Stepped {
        steps::resume(maker, next, reply)
    }
}

/// ID2D1DeviceContext::CreateBitmapFromWicBitmap (1.1)。記述は形式、透け、点の数、選択肢、色の文脈の六語。
pub struct CreateContextBitmapFromWicBitmap;

impl Operation for CreateContextBitmapFromWicBitmap {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Maker<'a>;
    type Ask = Sourcing;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の出力先か、測っていない選択肢か色の文脈
    /// - 後: 作れない選択肢か点の数の誤りは NULL を書いた E_INVALIDARG。他は源の形式を聞き、作ったビットマップは選択肢を持つ @test(sake_d2d1_core::wic::making::tests::context_options_are_checked_first) @test(sake::guests d2dwic::the_default_host_matches_windows)
    fn start(mut maker: Maker<'_>, (this, source, properties, out): Self::Args) -> Stepped {
        let dots = target_dots(&maker, this.0)?;
        given(&[out])?;
        let [format, alpha, across, down, asked, colors] = if properties.get() == 0 { [0; 6] } else { words::<6>(&mut maker.guest, properties)? };
        match options(Asked { options: asked, colors }) {
            Options::Made => {}
            Options::Invalid => return turned_down(&mut maker.guest, out.get(), Refused::Argument),
            Options::Unmeasured => return Err(refused(D2d1Case::UnmeasuredOptions)),
        }
        let described = (properties.get() != 0).then_some([across, down]);
        let job = Job { target: this.0, source: source.0, out: out.get(), asked: [format, alpha], dots, options: Some(asked) };
        ask_format(&mut maker.guest, job, described)
    }

    /// # 契約
    /// - 拒む: 測っていない源の答えと、大き過ぎるビットマップ
    /// - 後: [`CreateBitmapFromWicBitmap`] と同じ @test(sake_d2d1_core::wic::making::tests::context_options_are_checked_first)
    fn resume(maker: Maker<'_>, next: Waiting, reply: Sourced) -> Stepped {
        steps::resume(maker, next, reply)
    }
}
