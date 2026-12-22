/*
 * 不可分の操作 (InterlockedCompareExchange・InterlockedExchangeAdd) と、触れない番地での不可分の操作の
 * 例外の縦断シナリオ (体験版 35b2 の mono.dll と VBB.exe)。
 *
 * - 比べて同じなら書き、違えば書かず、どちらも前の値を返す。足す方は前の値を返して 32 ビットで回る。
 * - 読み出し専用と触れないページでの例外の記録 (触れ方と番地)。比べて違うときも書く例外になるか。
 */
#include "sehseen.h"

IMPORT LONG WINAPI InterlockedIncrement(LONG *target);
IMPORT LONG WINAPI InterlockedDecrement(LONG *target);
IMPORT LONG WINAPI InterlockedExchange(LONG *target, LONG value);
IMPORT LONG WINAPI InterlockedExchangeAdd(LONG *target, LONG value);
IMPORT LONG WINAPI InterlockedCompareExchange(LONG *target, LONG value, LONG comparand);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);

#define MARK 1234u

static LONG *target;
static DWORD caught;

static void show(const char *name, LONG got, LONG value) {
    DWORD error = GetLastError();
    put(name);
    put(" got=");
    put_hex((DWORD)got);
    put(" value=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void compare(const char *name, LONG *place, LONG old, LONG value, LONG comparand) {
    LONG got;
    *place = old;
    SetLastError(MARK);
    got = InterlockedCompareExchange(place, value, comparand);
    show(name, got, *place);
}

static void add(const char *name, LONG *place, LONG old, LONG value) {
    LONG got;
    *place = old;
    SetLastError(MARK);
    got = InterlockedExchangeAdd(place, value);
    show(name, got, *place);
}

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught++;
    line("  code", record->code);
    line("  flags", record->flags);
    line("  params", record->params);
    line("  touch", record->params > 0 ? record->info[0] : 0xFFFFFFFFu);
    line("  at", record->params > 1 ? record->info[1] - (DWORD)target : 0xFFFFFFFFu);
    line("  error", GetLastError());
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void do_increment(void) {
    InterlockedIncrement(target);
}

static void do_decrement(void) {
    InterlockedDecrement(target);
}

static void do_exchange(void) {
    InterlockedExchange(target, 5);
}

static void do_add(void) {
    InterlockedExchangeAdd(target, 5);
}

static void do_equal(void) {
    InterlockedCompareExchange(target, 5, 7);
}

static void do_different(void) {
    InterlockedCompareExchange(target, 5, 8);
}

static void fault(const char *name, void (*body)(void)) {
    Registration frame;
    DWORD escaped;
    put(name);
    put(":\r\n");
    caught = 0;
    SetLastError(MARK);
    escaped = attempt(&frame, on_fault, body);
    line("  escaped", escaped);
    line("  caught", caught);
}

static void faults(const char *name) {
    put(name);
    put("\r\n");
    fault("increment", do_increment);
    fault("decrement", do_decrement);
    fault("exchange", do_exchange);
    fault("add", do_add);
    fault("compare.equal", do_equal);
    fault("compare.different", do_different);
}

void entry(void) {
    static LONG value;
    static LONG around[3];
    LONG *odd = (LONG *)((unsigned char *)around + 1);
    DWORD old = 0;
    unsigned char *pages;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("intercmp: start\r\n");
    compare("compare.equal", &value, 7, 9, 7);
    compare("compare.different", &value, 7, 9, 8);
    compare("compare.negative", &value, -1, 3, -1);
    compare("compare.odd", odd, 0x12345678, 0x55667788, 0x12345678);
    add("add", &value, 7, 5);
    add("add.negative", &value, 7, -9);
    add("add.wrap", &value, 0x7FFFFFFF, 1);
    add("add.around", &value, -1, 1);
    add("add.odd", odd, 0x12345678, 0x01010101);

    target = VirtualAlloc(NULL, 0x1000, 0x3000u, 4u);
    *target = 7;
    VirtualProtect(target, 0x1000, 2u, &old);
    faults("readonly");
    show("readonly.after", 0, *target);
    VirtualProtect(target, 0x1000, 1u, &old);
    faults("noaccess");
    target = NULL;
    faults("null");
    pages = VirtualAlloc(NULL, 0x2000, 0x3000u, 4u);
    target = (LONG *)(pages + 0xFFE);
    VirtualProtect(pages + 0x1000, 0x1000, 1u, &old);
    faults("cross.writable_noaccess");
    VirtualProtect(pages, 0x1000, 2u, &old);
    faults("cross.readonly_noaccess");
    VirtualProtect(pages + 0x1000, 0x1000, 4u, &old);
    faults("cross.readonly_writable");
    put("intercmp: end\r\n");
    ExitProcess(42);
}
