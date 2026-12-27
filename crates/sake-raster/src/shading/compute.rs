//! 計算の段: 一つの組の全ての糸を、[`LANES`] 個ずつ同じ命令で進め、順番の無い見え方への書き込みを集める。
//!
//! 読む命令に組の中の待ち合わせと組で分け持つ記憶は無いので、糸のまとまりは互いに依らない。

use sake_num::{Absent, OrAbsent as _};

use super::paint::Program;
use super::program::{PARTS, System};
use super::run::{LANES, Machine, NONE};

/// 順番の無い見え方への一つの書き込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// 見え方の口。
    pub slot: usize,
    /// 要素の番号。
    pub element: u32,
    /// 四つの要素。
    pub value: [u32; PARTS],
}

/// 組の中の通し番号 `flat` の糸の、組の中の番号。
///
/// # 契約
/// - 後: x が一番速く進む並びの番号。大きさ 0 の向きは 0 @test(a_compute_group_numbers_every_thread)
fn place(flat: u32, [width, height, _]: [u32; 3]) -> [u32; 3] {
    let plane = width.saturating_mul(height);
    let along = flat.checked_rem(width).absent(Absent::DividedByZero, 0);
    let down = flat.checked_div(width).and_then(|rows| rows.checked_rem(height)).absent(Absent::DividedByZero, 0);
    let deep = flat.checked_div(plane).absent(Absent::DividedByZero, 0);
    [along, down, deep]
}

/// 組 `group` の全ての糸を進め、書き込みを糸のまとまりの順に返す。
///
/// # 契約
/// - 後: 組の糸の数だけの糸が動き、糸の番号は組の番号と組の中の番号から @test(a_compute_group_numbers_every_thread) @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[must_use]
pub fn group(program: &Program, group: [u32; 3]) -> Vec<Written> {
    let (code, constants) = program.parts();
    let sizes = code.group;
    let [width, height, depth] = sizes;
    let threads = width.saturating_mul(height).saturating_mul(depth);
    let mut written = Vec::new();
    for start in (0..threads).step_by(LANES) {
        let mut machine = Machine::new(code, constants);
        let flats: [u32; LANES] = core::array::from_fn(|lane| start.saturating_add(sake_num::len32(lane).absent(Absent::PastEnd, u32::MAX)));
        machine.active = flats.map(|flat| if flat < threads { u32::MAX } else { 0 });
        for (register, system) in &code.systems {
            let Some(input) = machine.inputs.get_mut(*register) else { continue };
            let mut made = [NONE; PARTS];
            for (lane, flat) in flats.into_iter().enumerate() {
                let local = place(flat, sizes);
                let [x, y, z] = match system {
                    System::ThreadId => core::array::from_fn(|axis| {
                        let at = |values: &[u32; 3]| values.get(axis).copied().absent(Absent::PastEnd, 0);
                        at(&group).wrapping_mul(at(&sizes)).wrapping_add(at(&local))
                    }),
                    System::GroupId => group,
                    System::ThreadInGroup => local,
                    System::FlatInGroup => [flat, 0, 0],
                    System::Position | System::VertexId | System::InstanceId => [0; 3],
                };
                for (part, value) in made.iter_mut().zip([x, y, z, 0]) {
                    if let Some(slot) = part.get_mut(lane) {
                        *slot = value;
                    }
                }
            }
            *input = made;
        }
        machine.run(&Unsampled);
        written.append(&mut machine.written);
    }
    written
}

/// 計算の段の命令は標本を読まない (読む命令のあるシェーダは読まない)。
struct Unsampled;

impl super::run::Sampling for Unsampled {
    fn sample(&self, _: usize, _: usize, _: &super::run::Register, _: super::run::Level<'_>) -> super::run::Register {
        [NONE; PARTS]
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_compute_group_numbers_every_thread() {
        assert_eq!(place(0, [4, 2, 3]), [0, 0, 0]);
        assert_eq!(place(5, [4, 2, 3]), [1, 1, 0]);
        assert_eq!(place(23, [4, 2, 3]), [3, 1, 2]);
    }
}
