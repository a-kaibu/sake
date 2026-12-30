//! 無作為な命令一つと、その前の状態の決まり。

use super::*;

/// 作った命令と、その実行に要る条件。
pub(super) struct Case {
    pub(super) bytes: Vec<u8>,
    /// EBX が `scratch` の中央を指す必要があるか (メモリのオペランド、XLAT)。
    pub(super) ebx_points: bool,
    /// ESI・EDI が `scratch` の中を指す必要があるか (文字列命令)。
    pub(super) string: bool,
    /// 割り算 (`F6`/`F7` の /6・/7)。
    pub(super) divide: Option<(bool, u8)>,
    /// CMPXCHG8B の場所の EBX からの距離 (半分の場合で、EDX:EAX を場所の値と等しくする)。
    pub(super) compares_pair: Option<i8>,
}

/// ModRM を作る。メモリの形は `[ebx + disp8]` だけを使う。返す真偽はメモリの形かどうか。
fn modrm(rng: &mut Rng, reg: u8, allow_memory: bool, bytes: &mut Vec<u8>) -> (bool, u8) {
    if allow_memory && rng.below(3) == 0 {
        bytes.push(0x40 | (reg << 3) | 3);
        bytes.push((rng.below(96).cast_signed() - 48) as u8);
        (true, 3)
    } else {
        let rm = rng.reg();
        bytes.push(0xC0 | (reg << 3) | rm);
        (false, rm)
    }
}

fn imm(rng: &mut Rng, narrow: bool, wide: bool, bytes: &mut Vec<u8>) {
    let value = rng.value();
    let len = if !wide {
        1
    } else if narrow {
        2
    } else {
        4
    };
    bytes.extend_from_slice(&value.to_le_bytes()[..len]);
}

pub(super) fn generate(seed: u64) -> Case {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let mut bytes = Vec::new();
    let narrow = rng.below(4) == 0;
    if narrow {
        bytes.push(0x66);
    }
    let wide = rng.chance();
    let w = u8::from(wide);
    let mut case = Case { bytes: Vec::new(), ebx_points: false, string: false, divide: None, compares_pair: None };
    let reg = rng.reg();
    match rng.below(30) {
        0 | 1 => {
            // 二項演算: r/m と r の 4 つの形。
            bytes.push((rng.small(8)) << 3 | (rng.small(2)) << 1 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        2 => {
            // 二項演算: 累算器と即値。
            bytes.push((rng.small(8)) << 3 | 4 | w);
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        3 | 4 => {
            // 二項演算: r/m と即値 (0x80・0x81・0x83)。
            let short = wide && rng.chance();
            bytes.push(if short { 0x83 } else { 0x80 | w });
            let digit = rng.small(8);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            imm(&mut rng, narrow, wide && !short, &mut bytes);
        }
        5 => {
            bytes.push(0x84 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        6 => {
            bytes.push(0xF6 | w);
            let digit = rng.small(2);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        7 => {
            bytes.push(0x88 | (rng.small(2)) << 1 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        8 => {
            bytes.push(0xC6 | w);
            case.ebx_points = modrm(&mut rng, 0, true, &mut bytes).0;
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        9 => {
            // MOVZX・MOVSX。
            bytes.extend_from_slice(&[0x0F, rng.pick(&[0xB6, 0xB7, 0xBE, 0xBF])]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        10 => {
            // LEA: `[base + index * scale + disp32]`。
            let (base, index) = (rng.reg(), rng.reg());
            bytes.extend_from_slice(&[0x8D, 0x80 | (reg << 3) | 4, (rng.small(4)) << 6 | index << 3 | base]);
            bytes.extend_from_slice(&rng.value().to_le_bytes());
        }
        11 => {
            bytes.push(0x86 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        12 => {
            // INC・DEC・NOT・NEG。
            let (opcode, digit) = rng.pick(&[(0xFE, 0), (0xFE, 1), (0xF6, 2), (0xF6, 3)]);
            bytes.push(opcode | w);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
        }
        13 | 14 => {
            // 累算器の掛け算・割り算。
            let digit = 4 + rng.small(4);
            bytes.push(0xF6 | w);
            let (memory, rm) = modrm(&mut rng, digit, true, &mut bytes);
            case.ebx_points = memory;
            if digit >= 6 {
                case.divide = Some((digit == 7, if memory { 0xFF } else { rm }));
            }
        }
        15 => {
            // IMUL の 2 オペランド・3 オペランドの形。
            match rng.below(3) {
                0 => {
                    bytes.extend_from_slice(&[0x0F, 0xAF]);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                }
                1 => {
                    bytes.push(0x69);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                    imm(&mut rng, narrow, true, &mut bytes);
                }
                _ => {
                    bytes.push(0x6B);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                    bytes.push(rng.byte());
                }
            }
        }
        16..=18 => {
            // シフト・回転。
            let form = rng.below(3);
            bytes.push([0xC0, 0xD0, 0xD2][form as usize] | w);
            let digit = rng.small(8);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            if form == 0 {
                bytes.push(if rng.chance() { rng.small(34) } else { rng.byte() });
            }
        }
        19 => {
            // SHLD・SHRD。16 ビットで回数が 16 を超えると結果が定まらないので作らない。
            let by_cl = rng.chance();
            bytes.extend_from_slice(&[0x0F, if rng.chance() { 0xA4 } else { 0xAC } | u8::from(by_cl)]);
            case.ebx_points = modrm(&mut rng, reg, !by_cl, &mut bytes).0;
            if !by_cl {
                bytes.push(if narrow { rng.small(17) } else { rng.byte() });
            } else if narrow {
                // 回数が CL から来る形は 32 ビットだけにする。
                bytes.remove(0);
            }
        }
        20 => {
            // ビット検査。メモリが相手のときは、隣の語へ出ない即値の番号だけを使う。
            if rng.chance() {
                bytes.extend_from_slice(&[0x0F, rng.pick(&[0xA3, 0xAB, 0xB3, 0xBB])]);
                modrm(&mut rng, reg, false, &mut bytes);
            } else {
                bytes.extend_from_slice(&[0x0F, 0xBA]);
                let digit = 4 + rng.small(4);
                case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
                bytes.push(rng.byte());
            }
        }
        21 => {
            bytes.extend_from_slice(&[0x0F, 0xBC | u8::from(rng.chance())]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        22 => {
            // BSWAP は 32 ビットだけ。
            bytes.clear();
            bytes.extend_from_slice(&[0x0F, 0xC8 | rng.reg()]);
        }
        23 => {
            // XADD・CMPXCHG・CMPXCHG8B (メモリの形だけがある)。
            match rng.below(3) {
                0 => {
                    let disp = (rng.below(96).cast_signed() - 48) as u8;
                    bytes.extend_from_slice(&[0x0F, 0xC7, 0x4B, disp]);
                    case.ebx_points = true;
                    case.compares_pair = Some(disp.cast_signed());
                }
                which => {
                    bytes.extend_from_slice(&[0x0F, if which == 1 { 0xC0 } else { 0xB0 } | w]);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                }
            }
        }
        24 => {
            bytes.extend_from_slice(&[0x0F, 0x90 | rng.small(16)]);
            case.ebx_points = modrm(&mut rng, 0, true, &mut bytes).0;
        }
        25 => {
            bytes.extend_from_slice(&[0x0F, 0x40 | rng.small(16)]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        26 => {
            // オペランドを持たない命令。
            let opcode = rng.pick(&[0x98, 0x99, 0x9E, 0x9F, 0xF5, 0xF8, 0xF9, 0xFC, 0xFD, 0x90, 0xD7]);
            bytes.push(opcode);
            case.ebx_points = opcode == 0xD7;
        }
        27 => {
            bytes.push(0x90 | rng.reg());
        }
        28 => {
            bytes.push(0xB0 | u8::from(wide) << 3 | if wide { rng.reg() } else { rng.small(8) });
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        _ => {
            // 文字列命令。繰り返しの接頭辞は 66 より前に置く。
            let opcode = rng.pick(&[0xA4, 0xA6, 0xAA, 0xAC, 0xAE]) | w;
            match rng.below(3) {
                0 => {}
                1 => bytes.insert(0, 0xF3),
                _ => bytes.insert(0, 0xF2),
            }
            bytes.push(opcode);
            case.string = true;
        }
    }
    case.bytes = bytes;
    case
}
