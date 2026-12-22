// sail-x86 の模型 (Sail の形式意味論から作った C++) を、checks/x86-oracle の相手にする。
//
// 使い方: sail-step <共有の頁のファイル> <intel|amd>
//
// 標準入力から状態を一つ読み、一命令だけ進め、止まった理由と状態を標準出力へ書く。頁は共有のファイルに
// CODE・DATA・FROZEN の順に並ぶ (src/traced.rs の MAPS と同じ番地と許可)。頁の例外は、模型が自分の頁表から決める。

#include "sail_x86_model.h"
#include "x86-helpers.h"

#include <cfenv>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>

namespace {

constexpr u64 PAGE = 4096;

struct Map {
  u64 at, len;
  bool write, execute;
};
constexpr Map MAPS[] = {
    {0x50000000, PAGE, false, true},
    {0x60000000, 4 * PAGE, true, false},
    {0x60004000, PAGE, false, false},
};
// 模型の頁表を置く番地 (利用者からは見えない)。
constexpr u64 TABLES = 0x70000000;

constexpr u64 PRESENT = 1, WRITE = 2, USER = 4, NO_EXECUTE = 1ull << 63;
constexpr u64 TF = 1 << 8;

// src/sail.rs の Record と同じ並び。
struct Record {
  u64 regs[16];
  u64 rip, flags, fs_base, gs_base;
  u8 xmm[16][16];
  u64 mxcsr;
  // 例外の番号。1 (#DB) は一命令を終えたこと。
  u64 vector;
  // #PF の番地。
  u64 address;
  // x87 の制御語・状態語・縮めたタグ・FOP・FIP・FDP と、ST(0) からの 80 ビットの値 (FXSAVE の欄と同じ意味)。
  u64 control, status;
  u32 tags, opcode;
  u64 ip, data;
  u8 stack[8][16];
};
static_assert(sizeof(Record) == 608);

[[noreturn]] void fail(const char *what) {
  perror(what);
  exit(2);
}

void *map_at(u64 at, u64 len, int flags, int file, u64 offset) {
  void *page = mmap((void *)at, len, PROT_READ | PROT_WRITE, flags | MAP_FIXED_NOREPLACE, file, (off_t)offset);
  if (page != (void *)at) fail("mmap");
  return page;
}

// MAPS だけを利用者に見せる頁表。番地はそのまま物理の番地になる。
void write_tables() {
  u64 *tables = (u64 *)map_at(TABLES, 16 * PAGE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  u64 used = 1;
  for (const Map &map : MAPS) {
    for (u64 at = map.at; at < map.at + map.len; at += PAGE) {
      u64 *table = tables;
      for (int shift = 39; shift > 12; shift -= 9) {
        u64 &entry = table[at >> shift & 511];
        if (entry == 0) entry = (TABLES + PAGE * used++) | PRESENT | WRITE | USER;
        table = (u64 *)(entry & ~(PAGE - 1));
      }
      table[at >> 12 & 511] = at | PRESENT | USER | (map.write ? WRITE : 0) | (map.execute ? 0 : NO_EXECUTE);
    }
  }
  if (used > 16) fail("頁表が足りない");
}

void read_all(void *to, size_t len) {
  if (fread(to, 1, len, stdin) == len) return;
  // 相手が終わったら、こちらも終わる。
  exit(feof(stdin) ? 0 : 2);
}

} // namespace

int main(int argc, char **argv) {
  if (argc != 3) {
    fprintf(stderr, "sail-step <頁のファイル> <intel|amd>\n");
    return 2;
  }
  int file = open(argv[1], O_RDWR);
  if (file < 0) fail(argv[1]);
  u64 offset = 0;
  for (const Map &map : MAPS) {
    map_at(map.at, map.len, MAP_SHARED, file, offset);
    offset += map.len;
  }
  write_tables();

  static x86::Model model;
  model.model_init();
  model.zinitializze_registers(UNIT);
  model.zx87_init(UNIT);
  x86::enable_all_features(model);
  model.zvendor = strcmp(argv[2], "amd") == 0 ? x86::zVendor_AMD : x86::zVendor_Intel;
  model.zcur_mode = x86::zLongMode;
  model.zcur_cpl = 3;
  model.zSegCache.data[x86::SEG_CS].zseg_l = 1;
  model.zEFER = 0xD01;       // SCE | LME | LMA | NXE
  model.zCR0 = 0x80050033;   // PG | AM | WP | NE | ET | MP | PE (Linux と同じ)
  model.zCR3 = TABLES;
  model.zCR4 = 0x10620;      // FSGSBASE | OSXMMEXCPT | OSFXSR | PAE

  // sake-x64 が読む命令は、この先の設定を変えない。一命令ごとに変わるものは、下で毎回入れ直す。
  for (Record record;;) {
    read_all(&record, sizeof record);
    fesetround(FE_TONEAREST);
    feclearexcept(FE_ALL_EXCEPT);
    model.zfault_pending = false;
    model.zsystem_state = x86::zSysRunning;

    for (int i = 0; i < 16; i++) model.zGPR.data[i] = record.regs[i];
    model.zRIP = record.rip;
    // 一命令 (REP は一回) ごとに #DB で止める。
    model.zwrite_rflags(record.flags | TF);
    model.zSegCache.data[x86::SEG_FS].zseg_base = record.fs_base;
    model.zSegCache.data[x86::SEG_GS].zseg_base = record.gs_base;
    model.mxcsr_state.mxcsr = (u32)record.mxcsr;
    model.mxcsr_state.pending_flags = 0;
    for (int i = 0; i < 16; i++) {
      u8 bytes[64] = {};
      memcpy(bytes, record.xmm[i], 16);
      x86::bytes_to_bits(&model.zZMM.data[i], bytes, 64, 512);
    }

    model.zx87_cw = record.control;
    model.zx87_sw = record.status;
    model.zx87_fop = record.opcode;
    model.zx87_fip = record.ip;
    model.zx87_fdp = record.data;
    const u64 top = record.status >> 11 & 7;
    u64 tags = 0;
    for (u64 i = 0; i < 8; i++) {
      x86::bytes_to_bits(&model.zx87_ST.data[(top + i) & 7], record.stack[i], 10, 80);
      if ((record.tags >> i & 1) == 0) tags |= 3ull << (2 * i);
    }
    model.zx87_tw = tags;

    model.zstep(UNIT);

    if (!model.zfault_pending) {
      fprintf(stderr, "一命令の後に止まらない (RIP %#lx, 状態 %d)\n", (unsigned long)model.zRIP, (int)model.zsystem_state);
      return 3;
    }
    record.vector = (u64)(i64)model.zfault_vector;
    record.address = model.zCR2;
    for (int i = 0; i < 16; i++) record.regs[i] = model.zGPR.data[i];
    record.rip = model.zRIP;
    record.flags = model.zread_rflags(UNIT);
    record.fs_base = model.zSegCache.data[x86::SEG_FS].zseg_base;
    record.gs_base = model.zSegCache.data[x86::SEG_GS].zseg_base;
    record.mxcsr = model.mxcsr_state.mxcsr;
    for (int i = 0; i < 16; i++) {
      u8 bytes[64];
      x86::bits_to_bytes(model.zZMM.data[i], bytes, 64);
      memcpy(record.xmm[i], bytes, 16);
    }
    record.control = model.zx87_cw;
    record.status = model.zx87_sw;
    record.tags = 0;
    record.opcode = (u32)model.zx87_fop;
    record.ip = model.zx87_fip;
    record.data = model.zx87_fdp;
    for (u64 i = 0; i < 8; i++) {
      if ((model.zx87_tw >> (2 * i) & 3) != 3) record.tags |= 1u << i;
      x86::bits_to_bytes(model.zx87_ST.data[((model.zx87_sw >> 11 & 7) + i) & 7], record.stack[i], 10);
    }
    if (fwrite(&record, sizeof record, 1, stdout) != 1 || fflush(stdout) != 0) fail("stdout");
  }
}
