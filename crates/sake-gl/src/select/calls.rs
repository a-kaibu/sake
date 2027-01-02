//! ゲストの呼ぶ glSelectBuffer と glRenderMode。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::Switched;
use crate::cases::GlCase;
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
/// ドライバーの選択と、書けないバッファ。
///
/// # 契約
/// - 拒む: ドライバーの文脈の GL_SELECT は扱わない
/// - 後: [`crate::select::Selection::switch`]。選択を終えたなら記録を書いてその数を返す @test(sake::guests glselect::the_default_host_matches_windows)
pub fn render_mode(mut state: View<'_>, (GlEnum(mode),): (GlEnum,)) -> Result<Answer, Halt> {
    let switched = state.act(|context, _| {
        // 0x1C02 は GL_SELECT。
        if context.groups.exact && mode == 0x1c02 {
            return Ok(None);
        }
        context.selection.switch(mode).map(Some)
    });
    match switched {
        None => Ok(Answer::new(0)),
        Some(None) => Err(Halt::Refused(GlCase::DriverSelection.into())),
        Some(Some(switched)) => {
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
