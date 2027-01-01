//! 16 ビットのプログラムのメタファイル: 大域の塊に書いた WMF を SetMetaFileBits でハンドルにし、PlayMetaFile で描く
//! (Castle of the Winds の地図の絵の順)。

use self::common::passes;
use sake_testkit::ne::{Program, Word};

#[path = "common/win16.rs"]
mod common;

/// (0, 0) から (8, 8) の長方形を描くレコード一つの WMF。
fn picture() -> Vec<u8> {
    let mut records = Vec::new();
    // Rectangle: 下、右、上、左。
    records.extend(7_u32.to_le_bytes());
    for value in [0x041B_u16, 8, 8, 0, 0] {
        records.extend(value.to_le_bytes());
    }
    records.extend(3_u32.to_le_bytes());
    records.extend(0_u16.to_le_bytes());
    let mut bytes = Vec::new();
    for value in [1_u16, 9, 0x0300] {
        bytes.extend(value.to_le_bytes());
    }
    // 大きさ (語) は、頭の 9 語とレコードの 10 語。
    bytes.extend(19_u32.to_le_bytes());
    bytes.extend(0_u16.to_le_bytes());
    bytes.extend(7_u32.to_le_bytes());
    bytes.extend(0_u16.to_le_bytes());
    bytes.extend(records);
    bytes
}

#[test]
fn a_metafile_in_a_global_block_plays_onto_a_bitmap() {
    let bytes = picture();
    let length = u16::try_from(bytes.len()).expect("短い絵");
    let mut program = Program::new();
    let source = program.data(&bytes);
    let [dc, bitmap, block, metafile] = program.rooms([2, 2, 2, 2]);
    program.push(0);
    program.call("GDI", "CREATECOMPATIBLEDC");
    program.store(Word::Ax, dc);
    for side in [16, 16, 1, 1] {
        program.push(side);
    }
    program.push_long(0);
    program.call("GDI", "CREATEBITMAP");
    program.store(Word::Ax, bitmap);
    program.push_at(dc);
    program.push_at(bitmap);
    program.call("GDI", "SELECTOBJECT");
    // GlobalAlloc(GMEM_MOVEABLE, 長さ)
    program.push(2);
    program.push_long(u32::from(length));
    program.call("KERNEL", "GLOBALALLOC");
    program.store(Word::Ax, block);
    program.push_at(block);
    program.call("KERNEL", "GLOBALLOCK");
    // MOV ES,DX / MOV DI,AX / MOV SI,source / MOV CX,length / CLD / REP MOVSB
    program.raw(&[0x8E, 0xC2, 0x89, 0xC7, 0xBE]);
    program.raw(&source.to_le_bytes());
    program.raw(&[0xB9]);
    program.raw(&length.to_le_bytes());
    program.raw(&[0xFC, 0xF3, 0xA4]);
    program.push_at(block);
    program.call("KERNEL", "GLOBALUNLOCK");
    program.push_at(block);
    program.call("GDI", "SETMETAFILEBITS");
    program.store(Word::Ax, metafile);
    program.push_at(dc);
    program.push_at(metafile);
    program.call("GDI", "PLAYMETAFILE");
    program.expect(Word::Ax, 1);
    // 内側は白い塗り、縁は黒い線 (どちらも DC の既定の道具)。
    for (x, want) in [(3, [0xFFFF, 0x00FF]), (0, [0, 0])] {
        program.push_at(dc);
        program.push(x);
        program.push(3);
        program.call("GDI", "GETPIXEL");
        program.expect(Word::Ax, want[0]);
        program.expect(Word::Dx, want[1]);
    }
    program.push_at(metafile);
    program.call("GDI", "DELETEMETAFILE");
    program.expect(Word::Ax, 1);
    // 塊でないハンドルはメタファイルにならない。
    program.push(0);
    program.call("GDI", "SETMETAFILEBITS");
    program.expect(Word::Ax, 0);
    program.exit(0);
    passes(program);
}
