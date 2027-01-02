//! ゲストの呼ぶ glSelectBuffer と glRenderMode。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Switched;
use crate::cases::GlCase;
use crate::frame::indexed;
use crate::view::View;

/// `glSelectBuffer(size, buffer)`。
///
/// # 契約
/// - 後: [`crate::select::Selection::give`]。glBegin と glEnd の間は GL_INVALID_OPERATION @test(calls_write_what_the_selection_takes) @test(sake::guests glselect::the_default_host_matches_windows)
pub fn select_buffer(mut state: View<'_>, (GlInt(size), at): (GlInt, Va)) -> Result<Answer, Halt> {
    state.act(|context, _| context.selection.give(size, at.get()));
    Ok(Answer::new(0))
}

/// `glRenderMode(mode)`。
///
/// # Errors
///
/// ドライバーの選択とフィードバックと、色の番号の形式の色を書くフィードバックと、書けないバッファ。
///
/// # 契約
/// - 拒む: ドライバーの文脈の GL_SELECT と GL_FEEDBACK は扱わない。色の番号の形式の、色を書く GL_FEEDBACK は扱わない
/// - 後: [`crate::select::Selection::switch`]。選択やフィードバックを終えたなら記録を書いてその数を返す @test(sake::guests glselect::the_default_host_matches_windows)
pub fn render_mode(mut state: View<'_>, (GlEnum(mode),): (GlEnum,)) -> Result<Answer, Halt> {
    let switched = state.act(|context, _| {
        // 0x1C01 は GL_FEEDBACK、0x1C02 は GL_SELECT。
        if context.groups.exact && (mode == 0x1c01 || mode == 0x1c02) {
            return Ok(Err(GlCase::DriverSelection));
        }
        let colored = context.selection.returned().is_some_and(|returned| returned.layout.has_color());
        if mode == 0x1c01 && colored && indexed(context.format) {
            return Ok(Err(GlCase::IndexedFeedback));
        }
        context.selection.switch(mode).map(Ok)
    });
    match switched {
        None => Ok(Answer::new(0)),
        Some(Err(case)) => Err(Halt::Refused(case.into())),
        Some(Ok(switched)) => {
            let answer = switched.answer();
            let Switched { taken } = switched;
            if let Some((at, taken)) = taken {
                let bytes: Vec<u8> = taken.words.iter().flat_map(|word| word.to_le_bytes()).collect();
                state.put_whole(Va::new(at), &bytes, 4)?;
            }
            Ok(Answer::new(answer.cast_unsigned()))
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_mem::guest::Va;
    use sake_winapi::args::{GlEnum, GlInt};

    use super::{render_mode, select_buffer};
    use crate::view::testing::Host;

    proptest! {
        /// 当たりの無い名前の記録は書かず、0 を返す。
        #[test]
        fn calls_write_what_the_selection_takes(size in 0i32..32) {
            let mut host = Host::new();
            select_buffer(host.view(), (GlInt(size), Va::new(0x100))).unwrap();
            prop_assert_eq!(host.context.selection.buffer().at, 0x100);
            prop_assert_eq!(render_mode(host.view(), (GlEnum(0x1c02),)).unwrap(), sake_winapi::step::Answer::new(0));
            prop_assert!(host.context.selection.is_selecting());
            host.context.selection.picking().unwrap().touch(5);
            let hits = render_mode(host.view(), (GlEnum(0x1c00),)).unwrap();
            prop_assert_eq!(hits, sake_winapi::step::Answer::new(if size < 3 { u32::MAX } else { 1 }));
            prop_assert_eq!(host.word(Va::new(0x104)), if size > 1 { 5 } else { 0 });
        }
    }
}
