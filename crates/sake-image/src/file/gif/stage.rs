//! 絵を画面に重ねるのに要る、画面の見出しと絵ごとの置き場所と扱い。

use sake_num::{Absent, OrAbsent as _};

use crate::Size;

use super::{Extension, Layout, Section, loops};

/// 絵の置き場所と扱い。扱いは次の扱いまで後の絵にも続く (GDI+ の読み方)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 画面の左からの位置。
    pub left: u16,
    /// 画面の上からの位置。
    pub top: u16,
    /// 待つ時間 (1/100 秒)。扱いの無い絵は 0。
    pub delay: u16,
    /// 次の絵の前の始末の番号。扱いの無い絵は 0。
    pub disposal: u8,
    /// 透明な番目。
    pub clear: Option<u8>,
}

/// ファイルの画面と絵の並び。
#[derive(Debug, PartialEq, Eq)]
pub struct Stage {
    /// 画面の大きさ。
    pub screen: Size,
    /// 全体の色の表。
    pub global: Option<Vec<u32>>,
    /// 背景の番目。
    pub background: u8,
    /// 繰り返しの回数。繰り返しの拡張が無ければ `None`。
    pub loops: Option<u16>,
    /// 絵の順の扱い。
    pub shown: Vec<Shown>,
}

/// `data` の画面と絵の並び。
///
/// # 契約
/// - 拒む: 読めないファイルと、繰り返しの拡張の中身が回数一つでないものは `None` @test(a_stage_lists_each_picture)
/// - 後: 絵ごとの扱いは [`super::read`] の絵と同じ順 @test(a_stage_lists_each_picture)
#[must_use]
pub fn stage(data: &[u8]) -> Option<Stage> {
    let layout = Layout::read(data).ok()?;
    let [.., w0, w1, h0, h1, _, background, _] = layout.head;
    let mut control = None;
    let mut times = None;
    let mut shown = Vec::new();
    for section in &layout.sections {
        match section {
            Section::Extension(Extension::Control(fields)) => control = Some(*fields),
            Section::Extension(Extension::Other { label, body, .. }) => {
                if let Some(rest) = loops(*label, body) {
                    let &[3, 1, low, high] = rest else { return None };
                    times = Some(u16::from_le_bytes([low, high]));
                }
            }
            Section::Shot(shot) => {
                let [l0, l1, t0, t1, ..] = shot.head;
                let [flags, d0, d1, index] = control.absent(Absent::Unset, [0; 4]);
                shown.push(Shown {
                    left: u16::from_le_bytes([l0, l1]),
                    top: u16::from_le_bytes([t0, t1]),
                    delay: u16::from_le_bytes([d0, d1]),
                    disposal: flags.wrapping_shr(2) & 7,
                    clear: (flags & 1 == 1).then_some(index),
                });
            }
        }
    }
    let screen = Size { width: u32::from(u16::from_le_bytes([w0, w1])), height: u32::from(u16::from_le_bytes([h0, h1])) };
    Some(Stage { screen, global: layout.colors, background, loops: times, shown })
}
