/*
 * 見張りのページ (PAGE_GUARD) の縦断シナリオ (kernel32 の VirtualAlloc・VirtualProtect・VirtualQuery と
 * 例外の配送):
 *
 * - PAGE_GUARD を付けて確定できる権限と、拒む組み合わせ (PAGE_NOACCESS との組、PAGE_GUARD だけ、
 *   PAGE_NOCACHE との組)。
 * - 見張りのページへの読み・書き・実行は STATUS_GUARD_PAGE_VIOLATION を一度だけ上げ、見張りを外す。
 *   ハンドラが同じ命令で続けると、二度目は元の権限で通る。例外の記録の引数 (触れ方とアドレス)。
 * - VirtualQuery の見え方 (Protect と AllocationProtect)、VirtualProtect の前の権限。
 * - API が受け取り先として見張りのページへ書くとき (VirtualQuery の受け取り先)。
 *
 * アドレスそのものは書かず、確保の先頭との差だけを書く。
 */
#include "sehseen.h"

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

#define MARK 1234u
#define PAGE 0x1000u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_RELEASE 0x8000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READONLY 0x02u
#define PAGE_READWRITE 0x04u
#define PAGE_EXECUTE_READ 0x20u
#define PAGE_EXECUTE_READWRITE 0x40u
#define PAGE_GUARD 0x100u
#define PAGE_NOCACHE 0x200u
#define STATUS_GUARD_PAGE_VIOLATION 0x80000001u

/* 確保の先頭。 */
static DWORD base;
/* 体が触れるアドレス。 */
static volatile DWORD target;
/* 読んだ値。 */
static DWORD got;

/* ハンドラが見た例外の数と、最後の記録。 */
static DWORD caught;
static DWORD seen_code;
static DWORD seen_flags;
static DWORD seen_params;
static DWORD seen_info0;
static DWORD seen_info1;
static DWORD seen_address_is_eip;

/* 見張りの例外なら記録して同じ命令から続ける。他の例外 (または 4 回目) なら抜け出す。 */
static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    caught++;
    seen_code = record->code;
    seen_flags = record->flags;
    seen_params = record->params;
    seen_info0 = record->params > 0 ? record->info[0] : 0xFFFFFFFFu;
    seen_info1 = record->params > 1 ? record->info[1] - base : 0xFFFFFFFFu;
    seen_address_is_eip = (DWORD)record->address == ctx->eip ? 1u : 0u;
    if (record->code == STATUS_GUARD_PAGE_VIOLATION && caught < 4) {
        return CONTINUE_EXECUTION;
    }
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void do_read(void) {
    got = *(volatile DWORD *)target;
}

static void do_write(void) {
    *(volatile DWORD *)target = 0x5A5A5A5Au;
}

static void do_execute(void) {
    ((void (*)(void))target)();
}

static void touch(const char *name, void (*body)(void)) {
    Registration frame;
    DWORD escaped;
    caught = 0;
    seen_code = 0;
    seen_flags = 0;
    seen_params = 0;
    seen_info0 = 0;
    seen_info1 = 0;
    seen_address_is_eip = 0;
    got = 0;
    escaped = attempt(&frame, on_fault, body);
    put(name);
    put(":\r\n");
    line("  escaped", escaped);
    line("  caught", caught);
    line("  code", seen_code);
    line("  flags", seen_flags);
    line("  params", seen_params);
    line("  info0", seen_info0);
    line("  info1", seen_info1);
    line("  address_is_eip", seen_address_is_eip);
    line("  got", got);
}

static void query(const char *name, DWORD address) {
    Info info;
    DWORD ret;
    SetLastError(MARK);
    ret = VirtualQuery((const void *)address, &info, sizeof info);
    put(name);
    put(":\r\n");
    line("  ret", ret);
    line("  error", GetLastError());
    if (ret == 0) {
        return;
    }
    line("  base", info.base - base);
    line("  allocation_protect", info.allocation_protect);
    line("  size", info.size);
    line("  state", info.state);
    line("  protect", info.protect);
}

static void protect(const char *name, DWORD address, DWORD size, DWORD value) {
    DWORD old = 0xEEEEEEEEu;
    BOOL ret;
    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)address, size, value, &old);
    put(name);
    put(":\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
    line("  old", old);
}

static void alloc(const char *name, DWORD type, DWORD value) {
    LPVOID p;
    SetLastError(MARK);
    p = VirtualAlloc(NULL, PAGE, type, value);
    put(name);
    put(":\r\n");
    line("  null", p == NULL ? 1u : 0u);
    line("  error", GetLastError());
    if (p != NULL) {
        Info info;
        VirtualQuery(p, &info, sizeof info);
        line("  allocation_protect", info.allocation_protect);
        line("  protect", info.protect);
        line("  state", info.state);
        VirtualFree(p, 0, MEM_RELEASE);
    }
}

void entry(void) {
    DWORD old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    /* 確定の時の権限。 */
    alloc("alloc.rw_guard", MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE | PAGE_GUARD);
    alloc("alloc.ro_guard", MEM_COMMIT | MEM_RESERVE, PAGE_READONLY | PAGE_GUARD);
    alloc("alloc.rx_guard", MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READ | PAGE_GUARD);
    alloc("alloc.rwx_guard", MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE | PAGE_GUARD);
    alloc("alloc.noaccess_guard", MEM_COMMIT | MEM_RESERVE, PAGE_NOACCESS | PAGE_GUARD);
    alloc("alloc.guard_only", MEM_COMMIT | MEM_RESERVE, PAGE_GUARD);
    alloc("alloc.guard_nocache", MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE | PAGE_GUARD | PAGE_NOCACHE);
    alloc("alloc.reserve_guard", MEM_RESERVE, PAGE_READWRITE | PAGE_GUARD);

    /* 4 ページ: 0 と 1 は読み書きの見張り、2 は読むだけの見張り、3 は見張りなし。 */
    base = (DWORD)VirtualAlloc(NULL, 4 * PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    line("region.null", base == 0 ? 1u : 0u);
    ((volatile DWORD *)base)[0] = 0x11111111u;
    ((volatile DWORD *)(base + 2 * PAGE))[0] = 0x22222222u;
    protect("protect.guard01", base, 2 * PAGE, PAGE_READWRITE | PAGE_GUARD);
    protect("protect.guard2", base + 2 * PAGE, PAGE, PAGE_READONLY | PAGE_GUARD);
    query("query.page0", base);
    query("query.page2", base + 2 * PAGE);
    query("query.page3", base + 3 * PAGE);

    target = base + 4;
    touch("read.page0", do_read);
    query("query.page0_after_read", base);
    query("query.page1_after_read", base + PAGE);
    touch("read.page0_again", do_read);

    target = base + PAGE + 8;
    touch("write.page1", do_write);
    query("query.page1_after_write", base + PAGE);
    line("write.page1_value", ((volatile DWORD *)(base + PAGE))[2]);

    target = base + 2 * PAGE;
    touch("write.page2", do_write);
    query("query.page2_after_write", base + 2 * PAGE);

    /* 見張りの付いた権限を、別の見張りの権限へ、見張りなしへ。 */
    protect("protect.again_guard", base, PAGE, PAGE_READONLY | PAGE_GUARD);
    protect("protect.drop_guard", base, PAGE, PAGE_READWRITE);
    protect("protect.noaccess_guard", base, PAGE, PAGE_NOACCESS | PAGE_GUARD);
    protect("protect.guard_only", base, PAGE, PAGE_GUARD);
    protect("protect.guard_nocache", base, PAGE, PAGE_READWRITE | PAGE_GUARD | PAGE_NOCACHE);
    query("query.page0_after_refused", base);

    /* 実行の見張り: ret を置いて見張りの付いた実行の権限にする。 */
    ((volatile unsigned char *)(base + 3 * PAGE))[0] = 0xC3;
    protect("protect.exec_guard", base + 3 * PAGE, PAGE, PAGE_EXECUTE_READ | PAGE_GUARD);
    target = base + 3 * PAGE;
    touch("execute.page3", do_execute);
    query("query.page3_after_execute", base + 3 * PAGE);

    /* API の受け取り先が見張りのページ。 */
    VirtualProtect((LPVOID)base, PAGE, PAGE_READWRITE | PAGE_GUARD, &old);
    {
        DWORD ret;
        SetLastError(MARK);
        ret = VirtualQuery((const void *)(base + PAGE), (Info *)(base + 16), sizeof(Info));
        line("api_out.ret", ret);
        line("api_out.error", GetLastError());
    }
    query("query.page0_after_api_out", base);

    ExitProcess(42);
}
