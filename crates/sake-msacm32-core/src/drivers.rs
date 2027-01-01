//! アプリが足した駆動部への仕事の手順。知らせの答えを順に受けて、終わりを出す。ゲストもホストも持たない。

use sake_winapi::encoding::Encoding;
use sake_save::Save;
use sake_winapi::portable::HandleOut;

use crate::script::{Script, Shown, Step, Values, Want, Whom};
use crate::state::Added;
use crate::answers::NOERROR;
use sake_num::host_len;

mod flow;
mod manage;
mod operation;
#[cfg(test)]
mod tests;

pub use self::flow::{Beginning, Start, StreamHead};
pub use self::manage::{SUPPORT_AT, SUPPORT_CONVERTER, Suggestion};
pub use self::operation::Operation;

/// ACM_STREAMOPENF_QUERY。
pub const OPEN_QUERY: u32 = 1;
/// ACMDRIVERDETAILS_SUPPORTF_LOCAL。
pub const LOCAL: u32 = 0x4000_0000;

/// acmStreamOpen の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OpenArgs {
    /// HACMSTREAM を書く先。
    pub out: HandleOut,
    /// HACMDRIVER。
    pub driver: u32,
    /// 元と先の形式。
    pub from: u32,
    /// 先の番地。
    pub to: u32,
    /// WAVEFILTER。
    pub filter: u32,
    /// 知らせの受け手と、その値。
    pub callback: u64,
    /// 呼び手の dwInstance。
    pub instance: u64,
    /// fdwOpen。
    pub flags: u32,
}

/// 手順の終わり。
pub enum Done {
    /// 関数の値。
    Answer(u32),
    /// 足した駆動部。
    Added(Added),
    /// 開いた駆動部。
    Opened(Whom),
    /// 駆動部の説明。
    Described(Vec<u8>),
    /// 形式の種類の説明。
    Tagged(Vec<u8>),
    /// 開いた流れか、Windows の駆動部で開くこと。
    Started(Start),
    /// 大きさ。
    Sized(u32),
    /// 片付け終えた。
    Left,
}

/// 手順 `operation` を初めから進める。
///
/// # 契約
/// - 拒む: 答えの要ること、扱わない使い方
/// - 後: 手順の終わり @test(prop_the_driver_operations_end_for_any_answers) @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Operation) -> Result<Done, _>)]
pub fn walk(script: &mut Script<'_>, operation: &Operation) -> Step<Done> {
    Ok(match operation {
        Operation::Add { whom, global, others, .. } => {
            script.ask(Want::Quiet)?;
            match manage::add(script, *whom, *global, others)? {
                Ok(added) => Done::Added(added),
                Err(answer) => Done::Answer(answer),
            }
        }
        Operation::Remove { whom, others, .. } => {
            script.ask(Want::Quiet)?;
            manage::remove(script, *whom, others.as_deref())?;
            Done::Answer(NOERROR)
        }
        Operation::Leave { everyone } => {
            manage::leave(script, everyone)?;
            Done::Left
        }
        Operation::Open { whom, .. } => match manage::open(script, *whom)? {
            Ok(whom) => Done::Opened(whom),
            Err(answer) => Done::Answer(answer),
        },
        Operation::Close { whom, .. } => {
            script.tell(*whom, crate::script::CLOSE, Values::default())?;
            Done::Answer(NOERROR)
        }
        Operation::Details { whom, .. } => {
            let size = crate::describe::driver::size(Encoding::Wide, whom.width);
            let asked = crate::script::block(&[size], host_len(size));
            let told = script.show(*whom, crate::script::DETAILS, Shown { block: asked, second: 0 })?;
            if told.value == NOERROR { Done::Described(told.block) } else { Done::Answer(told.value) }
        }
        Operation::Tag { whom, index, tag, flags, quiet, .. } => {
            if *quiet {
                script.ask(Want::Quiet)?;
            }
            let asked = crate::script::block(&[manage::TAG_SIZE, *index, *tag], host_len(manage::TAG_SIZE));
            let told = script.show(*whom, crate::script::TAG_DETAILS, Shown { block: asked, second: *flags })?;
            if told.value == NOERROR { Done::Tagged(told.block) } else { Done::Answer(told.value) }
        }
        Operation::Suggest(asked) => Done::Answer(manage::suggest(script, asked)?),
        Operation::Begin { asked, quiet, .. } => {
            if *quiet {
                script.ask(Want::Quiet)?;
            }
            Done::Started(flow::begin(script, asked)?)
        }
        Operation::Size { begun, bytes, back, .. } => match flow::size(script, begun, *bytes, *back)? {
            Ok(size) => Done::Sized(size),
            Err(answer) => Done::Answer(answer),
        },
        Operation::Prepare { handle, begun, head } => Done::Answer(flow::prepare(script, begun, *handle, head)?),
        Operation::Convert { begun, head, flags } => Done::Answer(flow::convert(script, begun, head, *flags)?),
        Operation::Unprepare { begun, head, before, .. } => Done::Answer(flow::unprepare(script, begun, head, before)?),
        Operation::End { begun, .. } => Done::Answer(flow::end(script, begun)?),
    })
}
