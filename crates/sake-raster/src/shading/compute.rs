//! 計算の段: 一つの組の全ての糸を、[`LANES`] 個ずつ同じ命令で進め、バッファを読み書きする。
//!
//! 組の糸は分け持つ記憶を読み書きし、待ち合わせでは全てのまとまりがそこに着くまで先のまとまりを進めない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::element::Element;
use super::paint::Program;
use super::program::{Layout, PARTS, Recipe, Source, Space, System};
use super::run::{LANES, Machine, NONE, Pause};

/// 一つの口のバッファの、見せる範囲のバイト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Window {
    /// 口の番号。
    pub slot: u32,
    /// 見せる範囲の中身。
    pub bytes: Vec<u8>,
    /// 順番の無い見え方の隠れた数え。
    pub count: u32,
    /// 型のある口の要素の形。
    pub element: Element,
    /// 宣言の並べ方。
    pub layout: Layout,
}

/// 計算の段の読み書きするバッファの全て。結び付いていない口は無い。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bank {
    /// 読むだけの口 (`t`)。
    pub read: Vec<Window>,
    /// 順番の無い見え方の口 (`u`)。
    pub written: Vec<Window>,
    /// 組の糸が分け持つ記憶 (`g`)。組を進める間だけ在る。
    pub shared: Vec<Window>,
}

impl Bank {
    /// `source` の口のバッファ。結び付いていなければ `None`。
    fn window(&self, source: &Source) -> Option<&Window> {
        let windows = match source.space {
            Space::Read => &self.read,
            Space::Written => &self.written,
            Space::Shared => &self.shared,
        };
        windows.iter().find(|window| window.slot == source.slot)
    }

    /// `source` の口の、位置 `at` からの 4 バイト。
    ///
    /// # 契約
    /// - 拒む: 結び付いていないか、範囲の外なら `None`
    /// - 後: その語 @test(a_compute_shader_is_read)
    fn word(&self, source: &Source, at: u32) -> Option<u32> {
        let bytes = &self.window(source)?.bytes;
        bytes.get(sake_num::host_len(at)..)?.first_chunk().copied().map(u32::from_le_bytes)
    }

    /// 型のある口の `index` 番の要素の四つの語。
    ///
    /// # 契約
    /// - 後: 結び付いていない口は全て 0。範囲の外は、読むだけの口では持つ要素が 0 で持たないアルファが 1、順番の無い見え方では全て 0 @test(a_compute_shader_is_read) @test(sake::guests d3d11bufread::the_default_host_matches_windows)
    pub(super) fn element(&self, source: &Source, index: u32) -> [u32; PARTS] {
        let Some(window) = self.window(source) else { return [0; PARTS] };
        let size = sake_num::host_len(window.element.size());
        let found = sake_num::host_len(index).checked_mul(size).and_then(|at| window.bytes.get(at..at.checked_add(size)?));
        match (found, source.space) {
            (Some(bytes), _) => window.element.read(bytes),
            (None, Space::Read) => window.element.read(&[]),
            (None, Space::Written | Space::Shared) => [0; PARTS],
        }
    }

    /// 口の要素の数。生の並びはバイト数。
    ///
    /// # 契約
    /// - 後: 結び付いていない口は 0 @test(sake::guests d3d11bufread::the_default_host_matches_windows)
    pub(super) fn length(&self, source: &Source) -> u32 {
        let Some(window) = self.window(source) else { return 0 };
        let bytes = sake_num::len32(window.bytes.len()).absent(Absent::PastEnd, u32::MAX);
        let size = match window.layout {
            Layout::Typed(_) => window.element.size(),
            Layout::Raw => 1,
            Layout::Structured(size) => size,
        };
        bytes.checked_div(size).absent(Absent::DividedByZero, 0)
    }

    /// 位置の語。
    ///
    /// # 契約
    /// - 後: 結び付いていない口と範囲の外は 0 @test(a_compute_shader_is_read)
    pub(super) fn load(&self, source: &Source, at: u32) -> u32 {
        self.word(source, at).absent(Absent::PastEnd, 0)
    }

    /// 順番の無い見え方の口 `slot` の数えを進める。`taking` は一つ引く。
    ///
    /// # 契約
    /// - 後: 足すときは前の値、引くときは後の値。結び付いていない口は 0 @test(a_compute_shader_is_read)
    pub(super) fn count(&mut self, slot: u32, taking: bool) -> u32 {
        let Some(window) = self.written.iter_mut().find(|window| window.slot == slot) else { return 0 };
        let before = window.count;
        window.count = if taking { before.wrapping_sub(1) } else { before.wrapping_add(1) };
        if taking { window.count } else { before }
    }

    /// 順番の無い見え方か分け持つ記憶の `slot` の、位置 `at` に語を書く。
    ///
    /// # 契約
    /// - 後: 結び付いていない口と範囲の外は何も変わらない @test(a_compute_shader_is_read)
    pub(super) fn store(&mut self, space: Space, slot: u32, at: u32, value: u32) {
        let windows = match space {
            Space::Read => return,
            Space::Written => &mut self.written,
            Space::Shared => &mut self.shared,
        };
        let Some(window) = windows.iter_mut().find(|window| window.slot == slot) else { return };
        let Some(word) = window.bytes.get_mut(sake_num::host_len(at)..).and_then(|rest| rest.first_chunk_mut()) else { return };
        *word = value.to_le_bytes();
    }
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

/// 組 `group` の全ての糸を進め、`bank` のバッファを読み書きする。糸のまとまりの順に進み、待ち合わせでは次の順へ回る。
///
/// # 契約
/// - 後: 組の糸の数だけの糸が動き、糸の番号は組の番号と組の中の番号から @test(a_compute_group_numbers_every_thread) @test(sake::guests d3d11compute::the_default_host_matches_windows)
/// - 後: 分け持つ記憶は組ごとに 0 から始まる @test(sake::guests d3d11shared::the_default_host_matches_windows)
pub fn group(program: &Program, group: [u32; 3], bank: &mut Bank) {
    let (code, constants) = program.parts();
    let [width, height, depth] = code.group;
    let threads = width.saturating_mul(height).saturating_mul(depth);
    bank.shared = code.shared.iter().map(|shared| Window { slot: shared.slot, bytes: vec![0; sake_num::host_len(shared.bytes)], count: 0, element: Element::WORD, layout: shared.layout }).collect();
    let mut waiting: Vec<Machine<'_>> = Vec::new();
    for start in (0..threads).step_by(LANES) {
        let mut machine = lanes(code, constants, group, start);
        machine.begin();
        if meets(&mut machine, bank) {
            waiting.push(machine);
        }
    }
    while !waiting.is_empty() {
        waiting.retain_mut(|machine| meets(machine, bank));
    }
    bank.shared = Vec::new();
}

/// `machine` を次の待ち合わせか終わりまで、`bank` を貸して進める。
///
/// # 契約
/// - 後: 待ち合わせで止まれば真 @test(a_compute_group_waits_at_a_barrier)
fn meets(machine: &mut Machine<'_>, bank: &mut Bank) -> bool {
    machine.bank = core::mem::take(bank);
    let pause = machine.resume(&Unsampled);
    *bank = core::mem::take(&mut machine.bank);
    pause == Pause::Met
}

/// 組 `group` の、通し番号 `start` から [`LANES`] 個の糸を進める所。
///
/// # 契約
/// - 後: 組の糸の数を超える並びは動かず、入力は糸の番号 @test(a_compute_shader_is_read)
fn lanes<'a>(code: &'a Recipe, constants: &'a [Vec<[u32; PARTS]>], group: [u32; 3], start: u32) -> Machine<'a> {
    let sizes = code.group;
    let [width, height, depth] = sizes;
    let threads = width.saturating_mul(height).saturating_mul(depth);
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
    machine
}

/// 計算の段の命令は標本を読まない (読む命令のあるシェーダは読まない)。
struct Unsampled;

impl super::run::Sampling for Unsampled {
    fn sample(&self, _: usize, _: usize, _: &super::run::Register, _: super::run::Level<'_>, _: Option<&super::run::Lane>, _: [i32; 3]) -> super::run::Register {
        [NONE; PARTS]
    }

    fn gather(&self, _: usize, _: usize, _: &super::run::Register, _: &super::run::Pick) -> super::run::Register {
        [NONE; PARTS]
    }

    fn extent(&self, _: usize, _: u32) -> super::sizes::Extent {
        super::sizes::Extent::default()
    }

    fn texel(&self, _: usize, _: &super::run::Register) -> super::run::Register {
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
