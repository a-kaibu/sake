//! AES の鍵の作り方と、塊の連鎖。

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use sake_cng_core::{Hash, Running};
use sake_save::Save;

use super::{BLOCK, Bits, Block, Mode};

/// 塊の暗号の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// 暗号化。
    Seal,
    /// 復号。
    Open,
}

/// 鍵を並べた AES。
enum Schedule {
    /// 128 ビット。
    B128(Box<Aes128>),
    /// 192 ビット。
    B192(Box<Aes192>),
    /// 256 ビット。
    B256(Box<Aes256>),
}

impl Schedule {
    /// `block` を向き `way` に通した値。
    fn through(&self, way: Way, block: Block) -> Block {
        let mut out = GenericArray::from(block);
        match (self, way) {
            (Schedule::B128(aes), Way::Seal) => aes.encrypt_block(&mut out),
            (Schedule::B192(aes), Way::Seal) => aes.encrypt_block(&mut out),
            (Schedule::B256(aes), Way::Seal) => aes.encrypt_block(&mut out),
            (Schedule::B128(aes), Way::Open) => aes.decrypt_block(&mut out),
            (Schedule::B192(aes), Way::Open) => aes.decrypt_block(&mut out),
            (Schedule::B256(aes), Way::Open) => aes.decrypt_block(&mut out),
        }
        out.into()
    }
}

/// `a` と `b` の排他的論理和。
fn mixed(mut a: Block, b: &Block) -> Block {
    for (to, from) in a.iter_mut().zip(b) {
        *to ^= from;
    }
    a
}

/// ハッシュ `hash` の値 `digest` から作る、鍵の材料。
fn material(hash: Hash, digest: &[u8]) -> Vec<u8> {
    match hash {
        Hash::Md5 | Hash::Sha1 => {}
        Hash::Sha256 | Hash::Sha384 | Hash::Sha512 => return digest.to_vec(),
    }
    let mut out = Vec::new();
    for pad in [0x36_u8, 0x5C] {
        let block: Vec<u8> = digest.iter().copied().chain(core::iter::repeat(0)).take(64).map(|byte| byte ^ pad).collect();
        let mut running = Running::new(hash);
        running.add(&block);
        out.extend(running.value());
    }
    out
}

/// AES の鍵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct AesKey {
    /// 鍵の長さ。
    bits: Bits,
    /// 鍵の並び。
    material: Vec<u8>,
    /// 取り出せるか。
    exportable: bool,
    /// 連鎖のしかた。
    mode: Mode,
    /// 初期の並び (KP_IV)。
    iv: Block,
    /// 暗号化の連鎖。
    sealing: Block,
    /// 復号の連鎖。
    opening: Block,
}

impl AesKey {
    /// ハッシュ `hash` の値 `digest` から長さ `bits` の鍵を作る。
    ///
    /// # 契約
    /// - 後: CBC で初期の並びが 0 の鍵。鍵の並びは冒頭の条件 @test(derived_keys_match_windows)
    #[must_use]
    pub fn derive(bits: Bits, exportable: bool, (hash, digest): (Hash, &[u8])) -> AesKey {
        let material: Vec<u8> = material(hash, digest).into_iter().take(usize::from(bits.bytes())).collect();
        AesKey {
            bits,
            material,
            exportable,
            mode: Mode::Cbc,
            iv: [0; BLOCK],
            sealing: [0; BLOCK],
            opening: [0; BLOCK],
        }
    }

    /// 鍵の長さ。
    ///
    /// # 契約
    /// - 後: 作ったときの長さ @test(derived_keys_match_windows)
    #[must_use]
    pub const fn bits(&self) -> Bits {
        self.bits
    }

    /// 取り出せるか。
    ///
    /// # 契約
    /// - 後: 作ったときの旗 @test(derived_keys_match_windows)
    #[must_use]
    pub const fn exportable(&self) -> bool {
        self.exportable
    }

    /// 連鎖のしかた。
    ///
    /// # 契約
    /// - 後: 最後に変えた値 @test(messages_round_trip)
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// 初期の並び。
    ///
    /// # 契約
    /// - 後: 最後に決めた値 @test(messages_round_trip)
    #[must_use]
    pub const fn iv(&self) -> Block {
        self.iv
    }

    /// 連鎖のしかたを変える。
    ///
    /// # 契約
    /// - 後: 両方の連鎖は初期の並びから始まる @test(messages_round_trip)
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.rewind();
    }

    /// 初期の並びを変える。
    ///
    /// # 契約
    /// - 後: 両方の連鎖は新しい並びから始まる @test(messages_round_trip)
    pub fn set_iv(&mut self, iv: Block) {
        self.iv = iv;
        self.rewind();
    }

    /// 両方の連鎖を初期の並びに戻す。
    fn rewind(&mut self) {
        self.sealing = self.iv;
        self.opening = self.iv;
    }

    /// 鍵を並べた AES。長さは作るときに確かめた。
    fn schedule(&self) -> Schedule {
        let mut key = [0; 32];
        for (to, from) in key.iter_mut().zip(&self.material) {
            *to = *from;
        }
        match self.bits {
            Bits::B128 => {
                let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, ..] = key;
                let key = [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15];
                Schedule::B128(Box::new(Aes128::new(&GenericArray::from(key))))
            }
            Bits::B192 => {
                let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19, a20, a21, a22, a23, ..] = key;
                let key = [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19, a20, a21, a22, a23];
                Schedule::B192(Box::new(Aes192::new(&GenericArray::from(key))))
            }
            Bits::B256 => Schedule::B256(Box::new(Aes256::new(&GenericArray::from(key)))),
        }
    }

    /// 塊の倍数の `data` をその場で暗号にする。`last` なら連鎖を初期の並びに戻す。
    ///
    /// # 契約
    /// - 前: `data` の長さは塊の倍数
    /// - 後: 分けて (`last` でなく) 通しても、まとめて通したのと同じ暗号文 @test(messages_round_trip)
    pub fn seal(&mut self, data: &mut [u8], last: bool) {
        let schedule = self.schedule();
        let mut chain = self.sealing;
        for chunk in data.chunks_exact_mut(BLOCK) {
            let mut block = [0; BLOCK];
            block.copy_from_slice(chunk);
            let out = match self.mode {
                Mode::Cbc => {
                    chain = schedule.through(Way::Seal, mixed(block, &chain));
                    chain
                }
                Mode::Ecb => schedule.through(Way::Seal, block),
                Mode::Cfb => fed_back(&schedule, Way::Seal, &mut chain, block),
            };
            chunk.copy_from_slice(&out);
        }
        self.sealing = if last { self.iv } else { chain };
    }

    /// 塊の倍数の `data` をその場で復号する。`last` なら連鎖を初期の並びに戻す。
    ///
    /// # 契約
    /// - 前: `data` の長さは塊の倍数
    /// - 後: [`AesKey::seal`] の逆 @test(messages_round_trip)
    pub fn open(&mut self, data: &mut [u8], last: bool) {
        let schedule = self.schedule();
        let mut chain = self.opening;
        for chunk in data.chunks_exact_mut(BLOCK) {
            let mut block = [0; BLOCK];
            block.copy_from_slice(chunk);
            let out = match self.mode {
                Mode::Cbc => {
                    let plain = mixed(schedule.through(Way::Open, block), &chain);
                    chain = block;
                    plain
                }
                Mode::Ecb => schedule.through(Way::Open, block),
                Mode::Cfb => fed_back(&schedule, Way::Open, &mut chain, block),
            };
            chunk.copy_from_slice(&out);
        }
        self.opening = if last { self.iv } else { chain };
    }
}

/// 1 バイトずつの帰還 (CFB-8) で `block` を向き `way` に通す。帰還の並び `chain` には暗号文のバイトが下から入る。
fn fed_back(schedule: &Schedule, way: Way, chain: &mut Block, mut block: Block) -> Block {
    for byte in &mut block {
        let [stream, ..] = schedule.through(Way::Seal, *chain);
        let out = *byte ^ stream;
        let cipher = match way {
            Way::Seal => out,
            Way::Open => *byte,
        };
        chain.rotate_left(1);
        if let Some(top) = chain.last_mut() {
            *top = cipher;
        }
        *byte = out;
    }
    block
}
