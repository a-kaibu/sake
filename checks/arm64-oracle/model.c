/*
 * Arm の公式の擬似コードから作られた Sail のモデル (rems-project/sail-arm の armv9.c) を、一命令ずつ動かす台。
 *
 * 標準入力から struct Input、標準出力へ struct Output を、入力が尽きるまで繰り返す (どちらも小さい順の生の並び)。
 * モデルの型の宣言 (model_types.h) は src/model.rs が armv9.c から抜き出す。
 */
#include <stdio.h>
#include <string.h>
#include "sail.h"
#include "rts.h"
#include "model_types.h"

#define CODE 0x10000u
#define DATA 0x20000u
#define DATA_BYTES 0x3000u
#define TABLES 0x1000u

struct State {
    uint64_t x[31];
    uint64_t sp, pc, tpidr, tpidrro;
    uint64_t v[32][2];
    uint32_t nzcv, fpcr, fpsr, pad;
};

struct Input {
    uint32_t word, pad;
    struct State state;
    unsigned char data[DATA_BYTES];
};

struct Output {
    /* 0: 完了した。1: 例外を取った (esr と far)。2: 例外を取らずにモデルが止まった。 */
    uint64_t kind, esr, far;
    struct State state;
    unsigned char data[DATA_BYTES];
};

extern struct zProcState zPSTATE;
extern bool have_exception;
extern bool z__BranchTaken, z__ExclusiveMonitorSet, zInGuardedPage;
extern uint64_t zBTypeNext, z_PC, zSP_EL0, zTPIDR_EL0, zTPIDRRO_EL0, zFAR_EL1, zVBAR_EL1, zELR_EL1;
extern struct Bits64 zSCR_EL3, zHCR_EL2, zSCTLR_EL1, zTCR_EL1, zMAIR_EL1, zCPACR_EL1, zCPTR_EL2, zCPTR_EL3, zMDSCR_EL1, zCNTKCTL_EL1,
    zESR_EL1, zFPCR, zFPSR, zTTBR0_NS, zCTR_EL0, zDCZID_EL0;
extern uint64_t zCNTFRQ_EL0;
extern bool z__tlb_enabled;
/* 解読が最後に当たった節の番号。戻さないと、それより前の節にある命令が全て未定義になる。 */
extern mach_int zSEE;
extern struct { size_t len; bool *data; } zFeatureImpl;
extern struct { size_t len; lbits *data; } z_Z;

#define REGISTERS(R) R(0) R(1) R(2) R(3) R(4) R(5) R(6) R(7) R(8) R(9) R(10) R(11) R(12) R(13) R(14) R(15) R(16) R(17) R(18) R(19) \
    R(20) R(21) R(22) R(23) R(24) R(25) R(26) R(27) R(28) R(29) R(30)
#define DECLARE(n) extern uint64_t zR##n;
REGISTERS(DECLARE)
#define ADDRESS(n) &zR##n,
static uint64_t *const registers[31] = { REGISTERS(ADDRESS) };

void model_init(void);
unit z__InitSystem(unit);
unit z__InstructionExecute(unit);

static void put(uint64_t at, uint64_t value, unsigned bytes) {
    for (unsigned i = 0; i < bytes; i++) write_mem(at + i, value >> (8 * i) & 0xFF);
}

/* 0x10000 は実行できる頁、0x20000 と 0x21000 は読み書き、0x22000 は読み出しだけ、他は無い頁。 */
static void map(void) {
    const uint64_t level1 = TABLES, level2 = TABLES + 0x1000, level3 = TABLES + 0x2000;
    const uint64_t page = 3 | 3 << 8 | 1 << 10, user = 1 << 6, read_only = 1 << 7, no_execute = UINT64_C(1) << 54;
    put(level1, level2 | 3, 8);
    put(level2, level3 | 3, 8);
    put(level3 + 0x10 * 8, 0x10000 | page | user | read_only, 8);
    put(level3 + 0x20 * 8, 0x20000 | page | user | no_execute, 8);
    put(level3 + 0x21 * 8, 0x21000 | page | user | no_execute, 8);
    put(level3 + 0x22 * 8, 0x22000 | page | user | read_only | no_execute, 8);
}

static void configure(void) {
    static const enum zFeature present[] = {
        zFEAT_AA64EL0, zFEAT_AA64EL1, zFEAT_AA64EL2, zFEAT_AA64EL3, zFEAT_EL0, zFEAT_EL1, zFEAT_EL2, zFEAT_EL3,
        zFEAT_AdvSIMD, zFEAT_FP, zFEAT_CRC32, zFEAT_LSE, zFEAT_AES, zFEAT_PMULL, zFEAT_SHA1, zFEAT_SHA256,
    };
    /* z__InitSystem は機能の表も作り直すので、機能はその後で決める。 */
    z__InitSystem(UNIT);
    for (size_t i = 0; i < zFeatureImpl.len; i++) zFeatureImpl.data[i] = false;
    for (size_t i = 0; i < sizeof present / sizeof *present; i++) zFeatureImpl.data[present[i]] = true;
    map();
    /* EL1 と EL2 は AArch64 で、EL0 の例外は EL1 が受ける。 */
    zSCR_EL3.zbits = 1 << 10 | 1;
    zHCR_EL2.zbits = UINT64_C(1) << 31;
    /* 39 ビットの番地、4 KiB の頁、普通のメモリ。利用者の番地の上の 8 ビットは見ない (TBI0。Linux と macOS と同じ)。 */
    zTCR_EL1.zbits = 25 | 1 << 8 | 1 << 10 | 3 << 12 | 25 << 16 | 1 << 23 | UINT64_C(1) << 37;
    zMAIR_EL1.zbits = 0xFF;
    zTTBR0_NS.zbits = TABLES;
    z__tlb_enabled = false;
    /* M・C・I、EL0 の SP の整列、DC ZVA・CTR_EL0・キャッシュの操作・WFI・WFE を EL0 に許す。DAIF は許さない (Linux と同じ)。 */
    zSCTLR_EL1.zbits = 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 11 | 1 << 12 | 1 << 14 | 1 << 15 | 1 << 16 | 1 << 18 | 1 << 22 | 1 << 23 | 1 << 26
        | 1 << 28 | 1 << 29;
    zCPACR_EL1.zbits = 3 << 20;
    zCPTR_EL2.zbits = 0;
    zCPTR_EL3.zbits = 0;
    /* EL0 にはデバッガーとの受け渡しのレジスタも許さない (TDCC。Linux と同じ)。 */
    zMDSCR_EL1.zbits = 1 << 12;
    zCNTKCTL_EL1.zbits = 2;
    zVBAR_EL1 = 0x40000;
    /* 製品が名乗る値 (crates/sake-arm64/src/exec.rs)。 */
    zCTR_EL0.zbits = 0x8444C004;
    zDCZID_EL0.zbits = 4;
    zCNTFRQ_EL0 = 1000000000;
}

static bool all(void *at, size_t bytes, FILE *file, bool out) {
    return (out ? fwrite(at, 1, bytes, file) : fread(at, 1, bytes, file)) == bytes;
}

int main(void) {
    static struct Input in;
    static struct Output out;
    model_init();
    configure();
    struct zProcState fresh = zPSTATE;
    fresh.zEL = 0;
    fresh.zSP = 0;
    fresh.znRW = 0;
    fresh.zM = 0;
    fresh.zD = fresh.zA = fresh.zI = fresh.zF = 0;
    fresh.zIL = fresh.zSS = fresh.zBTYPE = 0;
    while (all(&in, sizeof in, stdin, false)) {
        zPSTATE = fresh;
        zPSTATE.zN = in.state.nzcv >> 3 & 1;
        zPSTATE.zZ = in.state.nzcv >> 2 & 1;
        zPSTATE.zC = in.state.nzcv >> 1 & 1;
        zPSTATE.zV = in.state.nzcv & 1;
        have_exception = false;
        zSEE = -1;
        zInGuardedPage = false;
        zBTypeNext = 0;
        for (int i = 0; i < 31; i++) *registers[i] = in.state.x[i];
        for (int i = 0; i < 32; i++) {
            z_Z.data[i].len = 2048;
            mpz_import(*z_Z.data[i].bits, 2, -1, 8, 0, 0, in.state.v[i]);
        }
        zSP_EL0 = in.state.sp;
        z_PC = in.state.pc;
        zTPIDR_EL0 = in.state.tpidr;
        zTPIDRRO_EL0 = in.state.tpidrro;
        zFPCR.zbits = in.state.fpcr;
        zFPSR.zbits = in.state.fpsr;
        zESR_EL1.zbits = 0;
        zFAR_EL1 = 0;
        zELR_EL1 = 0;
        for (unsigned i = 0; i < DATA_BYTES; i++) write_mem(DATA + i, in.data[i]);
        if (in.state.pc % 4 == 0) put(in.state.pc, in.word, 4);

        z__InstructionExecute(UNIT);
        /* 次の件が、前の件の命令の語をデータとして読まないようにする。 */
        if (in.state.pc % 4 == 0) put(in.state.pc, 0, 4);

        memset(&out, 0, sizeof out);
        out.kind = zPSTATE.zEL != 0 ? 1 : have_exception ? 2 : 0;
        out.esr = zESR_EL1.zbits;
        out.far = zFAR_EL1;
        for (int i = 0; i < 31; i++) out.state.x[i] = *registers[i];
        for (int i = 0; i < 32; i++) {
            mpz_t low;
            mpz_init(low);
            mpz_fdiv_r_2exp(low, *z_Z.data[i].bits, 128);
            mpz_export(out.state.v[i], NULL, -1, 8, 0, 0, low);
            mpz_clear(low);
        }
        out.state.sp = zSP_EL0;
        out.state.pc = out.kind == 1 ? zELR_EL1 : z_PC;
        out.state.tpidr = zTPIDR_EL0;
        out.state.tpidrro = zTPIDRRO_EL0;
        out.state.nzcv = (uint32_t)(zPSTATE.zN << 3 | zPSTATE.zZ << 2 | zPSTATE.zC << 1 | zPSTATE.zV);
        out.state.fpcr = (uint32_t)zFPCR.zbits;
        out.state.fpsr = (uint32_t)zFPSR.zbits;
        for (unsigned i = 0; i < DATA_BYTES; i++) out.data[i] = (unsigned char)read_mem(DATA + i);
        if (!all(&out, sizeof out, stdout, true) || fflush(stdout) != 0) return 1;
    }
    return 0;
}
