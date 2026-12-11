/*
 * メモリの領域を問う縦断シナリオ (kernel32 の VirtualQuery):
 *
 * - スタック: 問うた変数のページから始まり、スレッド環境の StackBase で終わる確定した領域で、確保の
 *   先頭からの長さは実行ファイルの SizeOfStackReserve。
 * - VirtualAlloc の領域: 予約だけ、確定 (権限の違う並び)、確定を戻した後、解放した後 (空き)。
 *   確保の時の権限 (AllocationProtect) は後の確定の権限で変わらない。
 * - 実行ファイルのイメージ: 頭のページ、コード、読むだけのデータ。
 * - 空き: アドレス 0 の 64 KiB。利用者の範囲の外のアドレス。
 * - 長さが足りない・多い、書けない受け取り先。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。アドレスそのものは書かず、
 * 問うたアドレスや確保の先頭との差だけを書く。空き (MEM_FREE) の AllocationBase・AllocationProtect・
 * Protect・Type は文書で未定義なので書かない。空きの長さは他の確保の置き場所 (環境) で変わるので、
 * 下限以上かだけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_DECOMMIT 0x4000u
#define MEM_RELEASE 0x8000u
#define MEM_FREE 0x10000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READONLY 0x02u
#define PAGE_READWRITE 0x04u
#define PAGE_EXECUTE_READWRITE 0x40u

static const char constant[] = "vquery constant";

static void field(const char *name, const char *what, DWORD value) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* `address` を問い、値と最後のエラー、`origin` からの先頭と確保の先頭の差、長さ、状態を書く。
 * `at_least` が 0 でなければ、長さの代わりに `at_least` 以上かを書く (空きの長さは他の確保の置き場所で
 * 変わる)。 */
static void query_at_least(const char *name, DWORD address, DWORD origin, DWORD at_least);

static void query(const char *name, DWORD address, DWORD origin) {
    query_at_least(name, address, origin, 0);
}

static void query_at_least(const char *name, DWORD address, DWORD origin, DWORD at_least) {
    Info info;
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = VirtualQuery((const void *)address, &info, sizeof info);
    error = GetLastError();
    field(name, "ret", got);
    field(name, "error", error);
    if (got == 0) {
        return;
    }
    field(name, "base", info.base - origin);
    if (info.state == MEM_FREE) {
        field(name, "size_at_least", (DWORD)(info.size >= at_least));
        field(name, "state", info.state);
        return;
    }
    field(name, "allocation", info.allocation == 0 ? 0 : info.allocation - origin);
    field(name, "allocation_protect", info.allocation_protect);
    if (at_least == 0) {
        field(name, "size", info.size);
    } else {
        field(name, "size_at_least", (DWORD)(info.size >= at_least));
    }
    field(name, "state", info.state);
    field(name, "protect", info.protect);
    field(name, "type", info.type);
}

static void stack(void) {
    volatile DWORD local = 0;
    DWORD address = (DWORD)&local;
    DWORD top;
    DWORD reserve;
    const unsigned char *image = (const unsigned char *)GetModuleHandleA(NULL);
    const unsigned char *nt = image + *(const DWORD *)(image + 0x3C);
    Info info;
    DWORD got;
    __asm__ volatile("movl %%fs:4, %0" : "=r"(top));
    reserve = *(const DWORD *)(nt + 24 + 72);
    SetLastError(MARK);
    got = VirtualQuery((const void *)address, &info, sizeof info);
    line("stack.ret", got);
    line("stack.error", GetLastError());
    line("stack.base_is_page", (DWORD)(info.base == (address & ~0xFFFu)));
    line("stack.ends_at_top", (DWORD)(info.base + info.size == top));
    line("stack.reserve_below_top", (DWORD)(info.allocation + reserve == top));
    line("stack.allocation_protect", info.allocation_protect);
    line("stack.state", info.state);
    line("stack.protect", info.protect);
    line("stack.type", info.type);
}

static void regions(void) {
    DWORD p = (DWORD)VirtualAlloc(NULL, 0x20000, MEM_RESERVE, PAGE_READWRITE);
    DWORD q;
    line("virtual.reserved", (DWORD)(p != 0));
    query("virtual.reserve", p, p);
    line("virtual.commit_readonly", (DWORD)VirtualAlloc((LPVOID)(p + 0x1000), 0x1800, MEM_COMMIT, PAGE_READONLY) - p);
    query("virtual.head", p, p);
    query("virtual.readonly", p + 0x1234, p);
    query("virtual.tail", p + 0x3000, p);
    line("virtual.commit_readwrite", (DWORD)VirtualAlloc((LPVOID)(p + 0x3000), 0x1000, MEM_COMMIT, PAGE_READWRITE) - p);
    query("virtual.readonly_again", p + 0x1000, p);
    query("virtual.readwrite", p + 0x3FFF, p);
    line("virtual.commit_far", (DWORD)VirtualAlloc((LPVOID)(p + 0x5000), 0x1000, MEM_COMMIT, PAGE_READONLY) - p);
    query("virtual.between", p + 0x4000, p);
    query("virtual.far", p + 0x5000, p);
    query("virtual.last", p + 0x1FFFF, p);
    line("virtual.decommit", (DWORD)VirtualFree((LPVOID)(p + 0x1000), 0x1000, MEM_DECOMMIT));
    query("virtual.decommitted", p + 0x1000, p);
    line("virtual.release", (DWORD)VirtualFree((LPVOID)p, 0, MEM_RELEASE));
    query_at_least("virtual.released", p, p, 0x20000);

    q = (DWORD)VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_NOACCESS);
    query("virtual.noaccess", q + 0x8000, q);
    VirtualFree((LPVOID)q, 0, MEM_RELEASE);
    q = (DWORD)VirtualAlloc(NULL, 0x3000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE);
    query("virtual.execute", q, q);
    VirtualFree((LPVOID)q, 0, MEM_RELEASE);
}

static void image(void) {
    DWORD module = (DWORD)GetModuleHandleA(NULL);
    query("image.header", module, module);
    query("image.code", (DWORD)&image & ~0xFFFu, module);
    query("image.constant", (DWORD)constant & ~0xFFFu, module);
}

static void edges(void) {
    volatile DWORD local = 0;
    Info info[2];
    DWORD page;
    query_at_least("free.zero", 0, 0, 0x10000);
    query_at_least("free.low", 0x1234, 0, 0xF000);
    query("outside.top", 0x7FFF0000u, 0);
    query("outside.top_page_end", 0x7FFF0FFFu, 0);
    query("outside.top_second_page", 0x7FFF1000u, 0);
    query("outside.top_middle", 0x7FFF8000u, 0);
    query("outside.top_last", 0x7FFFFFFFu, 0);
    query("outside.kernel", 0x80000000u, 0);
    query("outside.kernel_last", 0xFFFEFFFFu, 0);
    query("outside.highest", 0xFFFF0000u, 0);
    query("outside.last", 0xFFFFFFFFu, 0);
    SetLastError(MARK);
    line("length.short.ret", VirtualQuery((const void *)&local, info, sizeof info[0] - 1));
    line("length.short.error", GetLastError());
    SetLastError(MARK);
    line("length.zero.ret", VirtualQuery((const void *)&local, info, 0));
    line("length.zero.error", GetLastError());
    SetLastError(MARK);
    line("length.long.ret", VirtualQuery((const void *)&local, info, sizeof info));
    line("length.long.error", GetLastError());
    SetLastError(MARK);
    line("buffer.null.ret", VirtualQuery((const void *)&local, NULL, sizeof info[0]));
    line("buffer.null.error", GetLastError());
    page = (DWORD)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READONLY);
    SetLastError(MARK);
    line("buffer.readonly.ret", VirtualQuery((const void *)&local, (Info *)page, sizeof info[0]));
    line("buffer.readonly.error", GetLastError());
    VirtualFree((LPVOID)page, 0, MEM_RELEASE);
}


static void protect_result(const char *name, BOOL ret, DWORD old) {
    put(name);
    put(".ret=");
    put_hex((DWORD)ret);
    put(" error=");
    put_hex(GetLastError());
    put(" old=");
    put_hex(old);
    put("\r\n");
}

static void protecting(void) {
    DWORD p = (DWORD)VirtualAlloc(NULL, 0x4000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    DWORD q = (DWORD)VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    DWORD old;
    line("protect.allocated", (DWORD)(p != 0 && q != 0));
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)p, 0x1000, PAGE_READONLY, &old); protect_result("protect.readonly", r, old); }
    query("protect.readonly.query", p, p);
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)(p + 0x1000), 0x1000, PAGE_EXECUTE_READWRITE, &old); protect_result("protect.exec", r, old); }
    query("protect.exec.query", p + 0x1000, p);
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)p, 0x1800, PAGE_READWRITE, &old); protect_result("protect.span", r, old); }
    query("protect.span.query", p + 0x1000, p);
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)p, 0x1000, 0, &old); protect_result("protect.invalid", r, old); }
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)p, 0, PAGE_READWRITE, &old); protect_result("protect.zero", r, old); }
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)q, 0x1000, PAGE_READWRITE, &old); protect_result("protect.reserved", r, old); }
    old = 0xdeadbeefu;
    SetLastError(MARK);
    { BOOL r = VirtualProtect((LPVOID)(p + 0x2100), 0x100, PAGE_READONLY, &old); protect_result("protect.unaligned", r, old); }
    query("protect.unaligned.query", p + 0x2000, p);
    VirtualFree((LPVOID)p, 0, MEM_RELEASE);
    VirtualFree((LPVOID)q, 0, MEM_RELEASE);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vquery: start\r\n");
    stack();
    regions();
    image();
    edges();
    protecting();
    put("vquery: exit\r\n");
    ExitProcess(42);
}
