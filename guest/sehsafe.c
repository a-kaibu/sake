/*
 * SafeSEH の表を持つ像の縦断シナリオ (guest/seh.h): lld-link の /SAFESEH が .safeseh で印を付けた
 * ハンドラの表 (読み込みの設定の SEHandlerTable・SEHandlerCount) を作る。Windows は表に載るハンドラを
 * 呼び、載らないハンドラを拒む (連なりが壊れたとして、未処理の例外の関数も呼ばずに例外の番号で終わる)。
 */
#include "seh.h"

/* 読み込みの設定 (IMAGE_LOAD_CONFIG_DIRECTORY32 の SEHandlerCount まで)。lld-link が表を作る。 */
typedef struct {
    DWORD size, time_date_stamp;
    unsigned short major, minor;
    DWORD global_flags_clear, global_flags_set, critical_section_timeout, decommit_free_block, decommit_total_free;
    DWORD lock_prefix_table, maximum_allocation, virtual_memory_threshold, process_heap_flags, process_affinity_mask;
    unsigned short csd_version, dependent_load_flags;
    DWORD edit_list, security_cookie, handler_table, handler_count;
} LoadConfig;

extern void *__safe_se_handler_table[];
extern char __safe_se_handler_count;

const LoadConfig _load_config_used = {
    .size = sizeof(LoadConfig),
    .handler_table = (DWORD)__safe_se_handler_table,
    .handler_count = (DWORD)&__safe_se_handler_count,
};

static DWORD listed_calls;

int __cdecl on_listed(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher);
__asm__(".safeseh _on_listed");

int __cdecl on_listed(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)dispatcher;
    listed_calls++;
    line("listed.code", record->code);
    ctx->eip += 6;
    return CONTINUE_EXECUTION;
}

static int __cdecl on_unlisted(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)frame;
    (void)dispatcher;
    line("unlisted.code", record->code);
    ctx->eip += 6;
    return CONTINUE_EXECUTION;
}

static long WINAPI on_filter(Pointers *pointers) {
    line("filter.code", pointers->record->code);
    line("filter.flags", pointers->record->flags);
    return EXCEPTION_EXECUTE_HANDLER;
}

/* 6 バイトの命令 (movl 0x10, %ecx) で読みのアクセス違反を起こす。 */
static __attribute__((noinline)) void do_read(void) {
    __asm__ volatile("movl 0x10, %%ecx\n\t" : : : "ecx", "memory");
}

void entry(void) {
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetUnhandledExceptionFilter(on_filter);
    attempt(&frame, on_listed, do_read);
    line("listed.calls", listed_calls);
    attempt(&frame, on_unlisted, do_read);
    line("unlisted.returned", 1);
    ExitProcess(42);
}
