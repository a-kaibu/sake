//! ロックしている段を読んでファイルにする。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::{At, Math, Need, Next, Saving};
use crate::calls::refused;
use crate::cases::D3dx9Case;
use crate::load::Format;
use crate::save::{self as rules, Container, Level, Source, Stored};

/// 段を読み、ファイルにして ID3DXBuffer に書くことを頼む。
///
/// # 契約
/// - 拒む: 読めない段は access violation、測っていない形式と矩形は止める
/// - 後: ファイルの中身を持つ [`Need::Fill`] @test(super::tests::a_surface_is_locked_saved_and_released)
pub(super) fn write(mut state: Math<'_>, saving: Saving) -> Next {
    let held = saving.held.as_slice();
    let format = held.first().map(|held| held.format).ok_or(Halt::Broken(Broken::State("取っていない段")))?;
    let source = Source::of(format).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    if matches!(source, Source::Blocks(_)) && saving.rect.get() != 0 {
        return Err(refused(D3dx9Case::UnmeasuredRect));
    }
    let mut pixels = Vec::with_capacity(held.len());
    for level in held {
        let rows = source.rows(level.size, level.pitch);
        let length = if rows.height == 0 { 0 } else { rows.length().ok_or(refused(D3dx9Case::UnmeasuredRect))? };
        let bytes = state.guest.read_vec(Va::new(level.bits), host_len(length))?;
        pixels.push((level.size, rules::packed(rows, &bytes)));
    }
    let levels: Vec<Level<'_>> = pixels.iter().map(|(size, rows)| Level { size: *size, rows }).collect();
    let file = match Container::of(saving.file).ok_or(refused(D3dx9Case::UnmeasuredFileFormat))? {
        Container::Dds => {
            let stored = match source {
                Source::Plain(format) => Stored::Plain(format),
                Source::Blocks(codec) => Stored::Blocks(codec.code()),
            };
            rules::dds(stored, &levels)
        }
        flat @ (Container::Bmp | Container::Tga) => {
            let level = *levels.first().ok_or(Halt::Broken(Broken::State("取っていない段")))?;
            let unpacked;
            let (format, level) = match source {
                Source::Plain(format) => (format, level),
                Source::Blocks(codec) => {
                    let control = state.cpu.as_deref().map(|cpu| cpu.fpu.control()).ok_or(Halt::Broken(Broken::State("呼んだスレッドの状態が無い")))?;
                    unpacked = rules::unpacked(codec, level, control).ok_or(Halt::Broken(Broken::State("読む画素が足りない")))?;
                    (Format::A8R8G8B8, Level { size: level.size, rows: &unpacked })
                }
            };
            if flat == Container::Tga { Some(rules::tga(format, level)) } else { rules::bmp(format, level) }
        }
    };
    let bytes = file.ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    Ok(Step::Ask(Need::Fill { out: saving.out, bytes }, Saving { at: At::Written, ..saving }))
}
