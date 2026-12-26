//! シェーダのクラスの結び付き (ID3D11ClassLinkage) と、クラスのインスタンス (ID3D11ClassInstance) の中身。
//!
//! 実機 (guest/d3d11linkage.golden): 名前の番号は結び付きごとに、型の名前とインスタンスの名前を別々に、初めて使った
//! 順に数える。拒んだ呼び出しは数えない。

use sake_save::Save;

/// クラスの結び付きが覚えた名前。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Names {
    /// GetClassInstance で尋ねたインスタンスの名前。
    #[save(1)]
    instances: Vec<Vec<u8>>,
    /// CreateClassInstance に渡した型の名前。
    #[save(2)]
    types: Vec<Vec<u8>>,
}

/// `name` の番号。無ければ末尾に足す。数が 32 ビットに収まらなければ `None`。
fn numbered(known: &mut Vec<Vec<u8>>, name: &[u8]) -> Option<u32> {
    if let Some(at) = known.iter().position(|one| one == name) {
        return u32::try_from(at).ok();
    }
    let at = u32::try_from(known.len()).ok()?;
    known.push(name.to_vec());
    Some(at)
}

/// インスタンスの番号の上限。これより小さい番号を受ける。
const INDICES: u32 = 0xFFFF;

/// CreateClassInstance に渡すずれ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offsets {
    /// 定数バッファの口。
    pub buffer: u32,
    /// 定数バッファの中の 16 バイトの単位。
    pub vector: u32,
    /// テクスチャの口。
    pub texture: u32,
    /// 取り方の口。
    pub sampler: u32,
}

impl Offsets {
    /// 口の数の中か。
    ///
    /// # 契約
    /// - 後: 定数バッファは 14、定数は 4096、テクスチャは 128、取り方は 16 より小さければ真 @test(offsets_stop_at_the_slot_counts)
    ///
    /// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn fits(self) -> bool {
        self.buffer < 14 && self.vector < 4096 && self.texture < 128 && self.sampler < 16
    }
}

/// クラスのインスタンス一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Instance {
    /// インスタンスの名前。型から作ったものは空。
    #[save(1)]
    pub name: Vec<u8>,
    /// 型の名前。名前で尋ねたものは空。
    #[save(2)]
    pub kind: Vec<u8>,
    /// D3D11_CLASS_INSTANCE_DESC の 8 語。
    #[save(3)]
    pub desc: [u32; 8],
}

impl Names {
    /// 型 `kind` とずれ `offsets` のインスタンス。
    ///
    /// # 契約
    /// - 拒む: 口の外のずれは名前を覚えず `None`
    /// - 後: 説明は、型の番号とずれと、作った旗の 1 @test(a_name_keeps_its_first_number)
    ///
    /// 篩型で絞らない: 語はどの値でも (口の外は拒む)
    #[must_use]
    pub fn created(&mut self, kind: &[u8], offsets: Offsets) -> Option<Instance> {
        if !offsets.fits() {
            return None;
        }
        let number = numbered(&mut self.types, kind)?;
        let Offsets { buffer, vector, texture, sampler } = offsets;
        Some(Instance { name: Vec::new(), kind: kind.to_vec(), desc: [0, 0, number, buffer, vector, texture, sampler, 1] })
    }

    /// 名前 `name` の `index` 番目のインスタンス。
    ///
    /// # 契約
    /// - 拒む: [`INDICES`] 以上の番号は名前を覚えず `None`
    /// - 後: 説明は、名前の番号と `index` で、他は 0 @test(a_name_keeps_its_first_number)
    ///
    /// 篩型で絞らない: 語はどの値でも (大きい番号は拒む)
    #[must_use]
    pub fn looked(&mut self, name: &[u8], index: u32) -> Option<Instance> {
        if index >= INDICES {
            return None;
        }
        let number = numbered(&mut self.instances, name)?;
        Some(Instance { name: name.to_vec(), kind: Vec::new(), desc: [number, index, 0, 0, 0, 0, 0, 0] })
    }
}

/// 名前を `room` バイトのバッファへ写すときに書くバイト。終わりの 0 を含めて `room` バイトまで。
///
/// # 契約
/// - 後: `room` が 0 なら何も書かず、他は名前の初めの `room - 1` バイトまでと 0 @test(a_copy_ends_with_zero_and_stays_in_the_room)
///
/// 篩型で絞らない: 大きさはどの値でも
#[must_use]
pub fn copied(name: &[u8], room: u32) -> Vec<u8> {
    let Some(most) = room.checked_sub(1) else { return Vec::new() };
    name.iter().zip(0..most).map(|(byte, _)| *byte).chain([0]).collect()
}

#[cfg(test)]
mod tests;
