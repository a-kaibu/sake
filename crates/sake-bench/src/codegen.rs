//! 生成した命令の数 (生成命令数のゲート)。
//!
//! 決まった命令の列 (fixture) を、実行の統括と同じ道 ([`sake_wasm::tier::prepare`] と
//! [`sake_wasm::tier::module`]) で Guest SSA と最適化の段の Wasm にして、その中身を種類ごとに数える。
//! 数は表のファイル `<dir>/codegen.<名前>.tsv` に、生成物そのもの (SSA と Wasm の一覧) は
//! `<dir>/codegen/<名前>.txt` に書き、変更前を測った表より数が増えれば落ちる。数が変わったときは、
//! 一覧の差分で何が増えた・減ったかを読める。
//!
//! Wasm は二通りに数える: 関数の全ての命令 (`wasm.*`) と、抜け道を通らない筋の命令 (`path.*`: 出口の
//! `if` を通らず、速い経路が当たり、周を繰り返さずに最後の出口で抜ける一回の実行で通る命令)。

use sake_census::{Census, Kind, SsaCensus, census, ssa_census};
use sake_harness::Code;
use sake_meter::Off;
use sake_wasm::head::{Head, Imports};

use crate::table::Table;

#[cfg(test)]
mod tests;

/// 命令の列を置くアドレス。
pub const BASE: u32 = sake_harness::CODE;

/// 一つの命令の列。
#[derive(Clone, Copy, Debug)]
pub struct Fixture {
    /// 表の名前 (`codegen.<name>`) と一覧のファイルの名前。
    pub name: &'static str,
    /// 何を確かめるか。
    pub about: &'static str,
    /// 命令のバイト列 ([`BASE`] に置く)。
    pub code: &'static [u8],
    /// 持ち上げる命令の数 (全ての命令。最後は分岐)。
    pub insts: usize,
}

/// 命令の列の一覧。どれも分岐で終わり、全ての命令を持ち上げる。
pub const FIXTURES: &[Fixture] = &[
    Fixture { name: "cmp-jb", about: "cmp eax, ecx; jb: 符号なしの比較と条件分岐", code: &[0x39, 0xC8, 0x72, 0x10], insts: 2 },
    Fixture { name: "cmp-jl", about: "cmp eax, 5; jl: 符号つきの比較と条件分岐", code: &[0x83, 0xF8, 0x05, 0x7C, 0x10], insts: 2 },
    Fixture { name: "cmp-jbe", about: "cmp ecx, edx; jbe: CF と ZF を読む条件分岐", code: &[0x39, 0xD1, 0x76, 0x10], insts: 2 },
    Fixture { name: "test-jz", about: "test eax, eax; jz: 論理演算のフラグと条件分岐", code: &[0x85, 0xC0, 0x74, 0x10], insts: 2 },
    Fixture { name: "add-adc-jc", about: "add eax, ebx; adc edx, ecx; jc: CF を受け渡す演算と分岐", code: &[0x01, 0xD8, 0x11, 0xCA, 0x72, 0x10], insts: 3 },
    Fixture { name: "inc-jb", about: "inc eax; jb: CF を変えない演算 (入口の CF を読む)", code: &[0x40, 0x72, 0x10], insts: 2 },
    Fixture { name: "partial", about: "add al, [esi]; mov ah, al; movzx ecx, ax; inc cx; jmp: 部分幅の演算", code: &[0x02, 0x06, 0x88, 0xC4, 0x0F, 0xB7, 0xC8, 0x66, 0x41, 0xEB, 0x10], insts: 5 },
    Fixture { name: "load-store", about: "mov eax, [esi+8]; add eax, [esi+12]; mov [edi+4], eax; jmp: 読み書き", code: &[0x8B, 0x46, 0x08, 0x03, 0x46, 0x0C, 0x89, 0x47, 0x04, 0xEB, 0x10], insts: 4 },
    Fixture { name: "prologue", about: "push ebp; mov ebp, esp; sub esp, 16; call: 関数の入口", code: &[0x55, 0x89, 0xE5, 0x83, 0xEC, 0x10, 0xE8, 0, 0, 0, 0], insts: 4 },
    Fixture { name: "epilogue", about: "leave; ret: 関数の出口", code: &[0xC9, 0xC3], insts: 2 },
    Fixture { name: "count-loop", about: "dec ecx; jnz 先頭: 自分へ戻る短いループ", code: &[0x49, 0x75, 0xFD], insts: 2 },
    Fixture {
        name: "ram-loop",
        about: "mov eax, [esi]; add eax, 1; mov [esi], eax; add esi, 4; dec ecx; jnz 先頭: 読み書きするループ",
        code: &[0x8B, 0x06, 0x83, 0xC0, 0x01, 0x89, 0x06, 0x83, 0xC6, 0x04, 0x49, 0x75, 0xF3],
        insts: 6,
    },
    Fixture { name: "setcc-cmov", about: "cmp eax, ecx; setl dl; cmovb ebx, ecx; jmp: フラグから値を作る", code: &[0x39, 0xC8, 0x0F, 0x9C, 0xC2, 0x0F, 0x42, 0xD9, 0xEB, 0x10], insts: 4 },
    Fixture { name: "shift-jz", about: "shl eax, cl; sar edx, 3; jz: シフトのフラグ (回数 0 は変えない)", code: &[0xD3, 0xE0, 0xC1, 0xFA, 0x03, 0x74, 0x10], insts: 3 },
    Fixture { name: "imul-jo", about: "imul eax, ecx; jo: 積のあふれ", code: &[0x0F, 0xAF, 0xC1, 0x70, 0x10], insts: 2 },
    Fixture { name: "div-const", about: "xor edx, edx; mov ecx, 10; div ecx; jmp: 定数で割る符号なしの割り算 (掛け算とシフトになる)", code: &[0x31, 0xD2, 0xB9, 0x0A, 0, 0, 0, 0xF7, 0xF1, 0xEB, 0x10], insts: 4 },
    Fixture { name: "idiv-const", about: "cdq; mov ecx, 7; idiv ecx; jmp: 定数で割る符号つきの割り算 (掛け算とシフトになる)", code: &[0x99, 0xB9, 0x07, 0, 0, 0, 0xF7, 0xF9, 0xEB, 0x10], insts: 4 },
    Fixture { name: "mul-jc", about: "mul ecx; jc: オペランド一つの掛け算 (EDX:EAX) と CF", code: &[0xF7, 0xE1, 0x72, 0x10], insts: 2 },
    Fixture { name: "div-reg", about: "div ecx; jmp: レジスタで割る割り算 (Wasm の割り算)", code: &[0xF7, 0xF1, 0xEB, 0x10], insts: 2 },
    Fixture { name: "bsf-jz", about: "bsf eax, ecx; jz: ビットの探索 (0 なら行き先を変えない)", code: &[0x0F, 0xBC, 0xC1, 0x74, 0x10], insts: 2 },
    Fixture { name: "mov-jmp", about: "mov eax, ebx; jmp: フラグを変えない命令と、次のブロックへのつなぎ", code: &[0x89, 0xD8, 0xEB, 0x10], insts: 2 },
    Fixture { name: "jmp-reg", about: "jmp eax: 行き先がレジスタの分岐", code: &[0xFF, 0xE0], insts: 1 },
    Fixture {
        name: "sse-loop",
        about: "cvtsi2sd xmm0, ecx; mulsd xmm0, xmm0; divsd xmm0, xmm2; addsd xmm1, xmm0; movsd [esp-16], xmm1; movsd xmm1, [esp-16]; dec ecx; jnz 先頭: SSE の浮動小数点のループ",
        code: &[
            0xF2, 0x0F, 0x2A, 0xC1, 0xF2, 0x0F, 0x59, 0xC0, 0xF2, 0x0F, 0x5E, 0xC2, 0xF2, 0x0F, 0x58, 0xC8, 0xF2, 0x0F, 0x11, 0x4C, 0x24, 0xF0, 0xF2, 0x0F, 0x10, 0x4C, 0x24, 0xF0, 0x49,
            0x75, 0xE1,
        ],
        insts: 8,
    },
    Fixture { name: "sse-packed", about: "movaps xmm0, xmm3; divps xmm0, xmm2; mulps xmm0, xmm2; addps xmm0, xmm2; addps xmm1, xmm0; movups [esp-32], xmm1; movups xmm1, [esp-32]; dec ecx; jnz 先頭: SSE のパックの浮動小数点のループ", code: &crate::synth::PACKED_BODY, insts: 9 },
    Fixture {
        name: "x87-loop",
        about: "mov [esp-8], ecx; fild dword [esp-8]; fmul st0, st0; fdiv st0, st2; faddp st1, st0; fst qword [esp-16]; fld qword [esp-16]; fstp st0; dec ecx; jnz 先頭: x87 の浮動小数点のループ",
        code: &[0x89, 0x4C, 0x24, 0xF8, 0xDB, 0x44, 0x24, 0xF8, 0xD8, 0xC8, 0xD8, 0xF2, 0xDE, 0xC1, 0xDD, 0x54, 0x24, 0xF0, 0xDD, 0x44, 0x24, 0xF0, 0xDD, 0xD8, 0x49, 0x75, 0xE5],
        insts: 10,
    },
    Fixture {
        name: "mmx-blend",
        about: "movd mm1, [esi]; punpcklbw mm1, mm7; paddw mm1, mm2; psrlw mm1, 1; packuswb mm1, mm1; por mm1, mm0; movq [edi], mm1; dec ecx; jnz 先頭: MMX の画素のループ",
        code: &[0x0F, 0x6E, 0x0E, 0x0F, 0x60, 0xCF, 0x0F, 0xFD, 0xCA, 0x0F, 0x71, 0xD1, 0x01, 0x0F, 0x67, 0xC9, 0x0F, 0xEB, 0xC8, 0x0F, 0x7F, 0x0F, 0x49, 0x75, 0xE7],
        insts: 9,
    },
    Fixture {
        name: "sse-blend",
        about: "movdqu xmm0, [esi]; movdqa xmm1, xmm0; punpcklbw xmm0, xmm7; punpckhbw xmm1, xmm7; pmullw xmm0, xmm2; pmullw xmm1, xmm2; paddusw xmm0, xmm3; paddusw xmm1, xmm3; psrlw xmm0, 8; psrlw xmm1, 8; packuswb xmm0, xmm1; movdqu [edi], xmm0; dec ecx; jnz 先頭: SSE2 の画素を重ねるループ (体験版 2199)",
        code: &[
            0xF3, 0x0F, 0x6F, 0x06, 0x66, 0x0F, 0x6F, 0xC8, 0x66, 0x0F, 0x60, 0xC7, 0x66, 0x0F, 0x68, 0xCF, 0x66, 0x0F, 0xD5, 0xC2, 0x66, 0x0F, 0xD5, 0xCA, 0x66, 0x0F, 0xDD, 0xC3, 0x66,
            0x0F, 0xDD, 0xCB, 0x66, 0x0F, 0x71, 0xD0, 0x08, 0x66, 0x0F, 0x71, 0xD1, 0x08, 0x66, 0x0F, 0x67, 0xC1, 0xF3, 0x0F, 0x7F, 0x07, 0x49, 0x75, 0xCB,
        ],
        insts: 14,
    },
    Fixture { name: "sse-move", about: "movaps xmm0, [esi]; xorps xmm1, xmm1; movdqu [edi], xmm0; movd eax, xmm2; jmp: 128 ビットの読み書きとビットの演算", code: &[0x0F, 0x28, 0x06, 0x0F, 0x57, 0xC9, 0xF3, 0x0F, 0x7F, 0x07, 0x66, 0x0F, 0x7E, 0xD0, 0xEB, 0x10], insts: 5 },
];

/// 名前 `name` の命令の列。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 名前が `name` の命令の列 @test(every_fixture_lifts_whole_and_has_a_distinct_name)
#[must_use]
pub fn find(name: &str) -> Option<Fixture> {
    FIXTURES.iter().copied().find(|fixture| fixture.name == name)
}

/// 表のシナリオの名前。
///
/// # 契約
/// - 後: `codegen.<名前>` @test(every_fixture_lifts_whole_and_has_a_distinct_name)
#[must_use]
pub fn scenario(fixture: Fixture) -> String {
    format!("codegen.{}", fixture.name)
}

/// 命令の列の生成物。
#[derive(Clone, Debug)]
pub struct Generated {
    /// Guest SSA の数と一覧。
    pub ssa: SsaCensus,
    /// Wasm の数と一覧。
    pub wasm: Census,
}

/// 命令の列 `fixture` を最適化の段で訳して数える。
///
/// # 契約
/// - 拒む: 持ち上げた命令の数が `insts` と違うか、分岐で終わらないか、module を作れないか読めなければ、その理由
/// - 後: 実行の統括と同じ道で作った Guest SSA と Wasm の数と一覧 @test(every_fixture_lifts_whole_and_has_a_distinct_name)
pub fn generate(fixture: Fixture) -> Result<Generated, String> {
    let mut bus = Code { base: BASE, bytes: fixture.code };
    let prepared = sake_wasm::tier::prepare(&mut bus, BASE, None, sake_wasm::TargetProfile::OPTIMIZING.block_limit, &mut Off);
    let block = prepared.block;
    if block.steps.len() != fixture.insts || block.stop != sake_ssa::ir::Stop::Branch {
        return Err(format!("{}: {} 命令を持ち上げて {:?} で止まった ({} 命令を分岐まで持ち上げるはず)", fixture.name, block.steps.len(), block.stop, fixture.insts));
    }
    let head = Head::new(Imports::Memory);
    let module = sake_wasm::tier::module(&head, &block).ok_or(format!("{}: module を作れない", fixture.name))?;
    Ok(Generated { ssa: ssa_census(&block), wasm: census(&module)? })
}

/// 命令の列 `fixture` の数を表 `table` に足す。
///
/// # 契約
/// - 拒む: generate と同じ
/// - 後: `codegen.<名前>` の行 (ssa.main・ssa.flags・ssa.exits・ssa.effects、種類ごとの wasm.*・path.*、wasm.bytes) を足し、生成物を返す @test(measured_rows_cover_every_kind)
/// - 変える: table
pub fn measure(table: &mut Table, fixture: Fixture) -> Result<Generated, String> {
    let generated = generate(fixture)?;
    let scenario = scenario(fixture);
    let mut put = |name: String, value: u64| {
        table.insert((scenario.clone(), name), value);
    };
    put("ssa.main".to_owned(), generated.ssa.main);
    put("ssa.flags".to_owned(), generated.ssa.flags);
    put("ssa.exits".to_owned(), generated.ssa.exits);
    put("ssa.effects".to_owned(), generated.ssa.effects);
    for kind in Kind::ALL {
        put(format!("wasm.{}", kind.name()), generated.wasm.all.get(kind.slot()).copied().unwrap_or(0));
        put(format!("path.{}", kind.name()), generated.wasm.path.get(kind.slot()).copied().unwrap_or(0));
    }
    put("wasm.total".to_owned(), generated.wasm.all.iter().sum());
    put("path.total".to_owned(), generated.wasm.path.iter().sum());
    put("wasm.bytes".to_owned(), generated.wasm.bytes);
    Ok(generated)
}

/// 生成物の一覧 (`<dir>/codegen/<名前>.txt` の中身)。
///
/// # 契約
/// - 後: 命令の列の説明とバイト、SSA の一覧、Wasm の一覧を並べた文字列 @test(listings_are_deterministic)
#[must_use]
pub fn listing(fixture: Fixture, generated: &Generated) -> String {
    let bytes: Vec<String> = fixture.code.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "# {} — {}\n# bytes: {}\n# sake bench --update が書く (docs/perf.md「生成した命令の数」)\n\n## Guest SSA\n{}\n## Wasm (> は抜け道を通らない筋)\n{}",
        fixture.name,
        fixture.about,
        bytes.join(" "),
        generated.ssa.listing,
        generated.wasm.listing
    )
}

/// 記録した一覧 `recorded` と今の一覧 `now` の最初の違い。
///
/// # 契約
/// - 後: 同じなら None、違えば最初に違う行の番号と前後の行 @test(listings_are_deterministic)
#[must_use]
pub fn first_difference(recorded: &str, now: &str) -> Option<String> {
    if recorded == now {
        return None;
    }
    let mut old = recorded.lines();
    let mut new = now.lines();
    let mut number = 0usize;
    loop {
        number = number.saturating_add(1);
        match (old.next(), new.next()) {
            (Some(a), Some(b)) if a == b => {}
            (a, b) => return Some(format!("{number} 行目: 記録 {:?} / 今 {:?}", a.unwrap_or("(終わり)"), b.unwrap_or("(終わり)"))),
        }
    }
}
