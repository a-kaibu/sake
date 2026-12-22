/*
 * 番地の値が変わるのを待つ関数 (kernelbase の WaitOnAddress・WakeByAddressSingle・WakeByAddressAll) の縦断シナリオ。
 * kernel32 は書き出さないので、Visual C++ の実行時と同じく api-ms-win-core-synch-l1-2-0 から GetProcAddress で引く。
 *
 * 待ちの確かめ方は srwlock.c と同じ: 起こす前は 100 ミリ秒の間に終わらず、起こすと終わる。
 * 起こされる順を書く所は、待つスレッドを 60 ミリ秒ずつ空けて並べる。
 */
#include "sehseen.h"

typedef const unsigned short *LPCWSTR;
typedef BOOL(WINAPI *WAIT_ON_ADDRESS)(volatile void *address, void *compare, DWORD size, DWORD milliseconds);
typedef void(WINAPI *WAKE_BY_ADDRESS)(void *address);

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);

#define PAGE_READONLY 0x02u
#define MARK 0x1234u
#define GAP 60u
#define SHORT 100u

static WAIT_ON_ADDRESS wait_on;
static WAKE_BY_ADDRESS wake_one;
static WAKE_BY_ADDRESS wake_all;

/* 8 バイトの境界に置いた、待つ値と比べる値。 */
static _Alignas(8) unsigned char watched[16];
static _Alignas(8) unsigned char compare[16];

static void say(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void find(const char *module, HANDLE handle, const char *name) {
    void *found;
    SetLastError(MARK);
    found = GetProcAddress(handle, name);
    put(module);
    put(".");
    say(name, found != NULL);
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof watched; i++) {
        watched[i] = (unsigned char)(0x10u + i);
        compare[i] = (unsigned char)(0x10u + i);
    }
}

/* 比べる値と違えば待たない。`size` の外の違いは見ない。 */
static void one_size(const char *name, DWORD size) {
    put(name);
    put(":\r\n");
    clear();
    SetLastError(MARK);
    say("same.timeout0", wait_on(watched, compare, size, 0));
    say("same.timeout30", wait_on(watched, compare, size, 30));
    compare[size] ^= 1;
    say("outside.differs", wait_on(watched, compare, size, 0));
    compare[size - 1] ^= 0x80;
    say("last.differs", wait_on(watched, compare, size, INFINITE));
    clear();
    compare[0] ^= 1;
    say("first.differs", wait_on(watched, compare, size, INFINITE));
}

static void refused(void) {
    clear();
    SetLastError(MARK);
    say("size0", wait_on(watched, compare, 0, 0));
    say("size3", wait_on(watched, compare, 3, 0));
    say("size5", wait_on(watched, compare, 5, 0));
    say("size16", wait_on(watched, compare, 16, 0));
    compare[0] ^= 1;
    say("size3.differs", wait_on(watched, compare, 3, 0));
    say("size3.null", wait_on(NULL, NULL, 3, 0));
    /* 境界に合わない番地。 */
    clear();
    say("unaligned2", wait_on(watched + 1, compare + 1, 2, 0));
    say("unaligned4", wait_on(watched + 1, compare + 1, 4, 0));
    say("unaligned4.differs", wait_on(watched + 1, compare, 4, 0));
    say("unaligned.compare", wait_on(watched, compare + 1, 4, 0));
}

/* 起こす番地は読まない。最後のエラーは変えない。 */
static void wake_nobody(void) {
    SetLastError(MARK);
    wake_one(watched);
    say("wake.one.nobody", 0);
    wake_all(watched);
    say("wake.all.nobody", 0);
    wake_one(NULL);
    say("wake.one.null", 0);
    wake_all(NULL);
    say("wake.all.null", 0);
    wake_one((void *)8);
    say("wake.one.unmapped", 0);
    /* 待つスレッドの無いときに起こした分は残らない。 */
    clear();
    say("wake.not_kept", wait_on(watched, compare, 4, 30));
}

/* 触れられない番地。 */
static DWORD raised_code;
static DWORD raised_params;
static DWORD raised_kind;
static DWORD raised_address;
/* 書く例外の番地から引く、確保したページの先頭。 */
static DWORD raised_base;

static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    raised_code = record->code;
    raised_params = record->params;
    raised_kind = record->info[0];
    raised_address = record->info[1] - raised_base;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void raised(const char *name, void (*body)(void)) {
    Registration frame;
    DWORD escaped;
    raised_code = 0;
    raised_params = 0;
    raised_kind = 0;
    raised_address = 0;
    escaped = attempt(&frame, on_raise, body);
    put(name);
    put(" escaped=");
    put_hex(escaped);
    put(" code=");
    put_hex(raised_code);
    put(" params=");
    put_hex(raised_params);
    put(" kind=");
    put_hex(raised_kind);
    put(" address=");
    put_hex(raised_address);
    put("\r\n");
}

static void null_address(void) {
    wait_on(NULL, compare, 8, 0);
}

static void null_compare(void) {
    wait_on(watched, NULL, 4, 0);
}

static unsigned char *fixed;

static void read_only8(void) {
    wait_on(fixed, compare, 8, 0);
}

/*
 * Windows は待つスレッドの列に加わってから値を読むので、読めずに抜けると、消えたスタックの記録が番地の列に残る。
 * 同じ列 (番地 32 バイトごと) を後で使う呼び出しは終わらないことがあるので、列の違う番地で一度ずつ、最後に呼ぶ。
 */
static void faults(void) {
    DWORD old;
    clear();
    /* 読むだけのページの、`watched` とも先頭とも列の違う番地 (中身は 0)。 */
    fixed = (unsigned char *)VirtualAlloc(NULL, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    raised_base = (DWORD)fixed;
    fixed += ((DWORD)watched >> 5 & 0x7Fu) == 10u ? 0x240 : 0x140;
    fixed[0] = compare[0];
    fixed[1] = compare[1];
    fixed[2] = compare[2];
    fixed[3] = compare[3];
    line("fixed.protect", (DWORD)VirtualProtect((LPVOID)raised_base, 0x1000, PAGE_READONLY, &old));
    SetLastError(MARK);
    say("fixed.size4", wait_on(fixed, compare, 4, 0));
    raised_base = (DWORD)fixed;
    raised("fixed.size8", read_only8);
    raised_base = 0;
    raised("fault.address", null_address);
    raised("fault.compare", null_compare);
}

/* 待つスレッド。*/
typedef struct {
    char name;
    unsigned char *address;
    DWORD size;
    DWORD milliseconds;
    DWORD error;
} Waiter;

static volatile LONG order_count;
static char order[16];

static DWORD WINAPI waiter(LPVOID parameter) {
    Waiter *self = parameter;
    unsigned char expected[8];
    DWORD i;
    DWORD got;
    for (i = 0; i < self->size; i++) {
        expected[i] = self->address[i];
    }
    SetLastError(MARK);
    got = (DWORD)wait_on(self->address, expected, self->size, self->milliseconds);
    self->error = GetLastError();
    order[InterlockedIncrement(&order_count) - 1] = self->name;
    return got;
}

static HANDLE start(Waiter *self, char name, unsigned char *address, DWORD size, DWORD milliseconds) {
    HANDLE thread;
    self->name = name;
    self->address = address;
    self->size = size;
    self->milliseconds = milliseconds;
    self->error = 0;
    thread = CreateThread(NULL, 0, waiter, self, 0, NULL);
    Sleep(GAP);
    return thread;
}

static void finish(const char *name, HANDLE thread, const Waiter *self) {
    DWORD code = 0;
    DWORD waited = WaitForSingleObject(thread, 5000);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    put(name);
    put(" waited=");
    put_hex(waited);
    put(" code=");
    put_hex(code);
    put(" error=");
    put_hex(self->error);
    put("\r\n");
}

static void show_order(const char *name) {
    order[order_count] = 0;
    put(name);
    put(".order=");
    put(order);
    put("\r\n");
    order_count = 0;
}

static void threads(void) {
    Waiter a, b, c;
    HANDLE ta, tb, tc;
    clear();
    /* 値が変わっただけでは起きず、起こすと起きる。 */
    ta = start(&a, 'a', watched, 4, INFINITE);
    watched[0] ^= 1;
    line("changed.asleep", WaitForSingleObject(ta, SHORT));
    wake_one(watched);
    finish("changed.woken", ta, &a);
    /* 値が変わらなくても、起こせば起きる。 */
    ta = start(&a, 'a', watched, 4, INFINITE);
    wake_one(watched);
    finish("same.woken", ta, &a);
    order_count = 0;

    /* 一つずつ起こす順。 */
    ta = start(&a, 'a', watched, 4, INFINITE);
    tb = start(&b, 'b', watched, 4, INFINITE);
    tc = start(&c, 'c', watched, 4, INFINITE);
    wake_one(watched);
    Sleep(GAP);
    line("single.first", (DWORD)order_count);
    wake_one(watched);
    Sleep(GAP);
    line("single.second", (DWORD)order_count);
    wake_one(watched);
    finish("single.a", ta, &a);
    finish("single.b", tb, &b);
    finish("single.c", tc, &c);
    show_order("single");

    /* 全てを起こす。大きさの違う待ちも同じ番地なら起きる。 */
    ta = start(&a, 'a', watched, 1, INFINITE);
    tb = start(&b, 'b', watched, 2, INFINITE);
    tc = start(&c, 'c', watched, 8, INFINITE);
    line("all.asleep", (DWORD)order_count);
    wake_all(watched);
    finish("all.a", ta, &a);
    finish("all.b", tb, &b);
    finish("all.c", tc, &c);
    order_count = 0;

    /* 隣の番地は起こさない。 */
    ta = start(&a, 'a', watched, 4, INFINITE);
    tb = start(&b, 'b', watched + 1, 1, INFINITE);
    tc = start(&c, 'c', watched + 4, 4, INFINITE);
    wake_all(watched + 2);
    wake_all(watched + 8);
    Sleep(SHORT);
    line("near.none", (DWORD)order_count);
    wake_all(watched + 1);
    Sleep(SHORT);
    show_order("near.byte1");
    wake_all(watched + 4);
    Sleep(SHORT);
    show_order("near.byte4");
    wake_all(watched);
    finish("near.a", ta, &a);
    finish("near.b", tb, &b);
    finish("near.c", tc, &c);
    order_count = 0;

    /* 時間切れのスレッドは列から抜け、次の一つが起きる。 */
    ta = start(&a, 'a', watched, 4, 120);
    tb = start(&b, 'b', watched, 4, INFINITE);
    finish("late.a", ta, &a);
    wake_one(watched);
    finish("late.b", tb, &b);
    show_order("late");
}

void entry(void) {
    static const unsigned short synch[] = {'a', 'p', 'i', '-', 'm', 's', '-', 'w', 'i', 'n', '-', 'c', 'o', 'r', 'e', '-', 's', 'y', 'n', 'c', 'h', '-', 'l', '1', '-', '2', '-', '0', 0};
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waitaddr: start\r\n");
    module = LoadLibraryExW(synch, NULL, 0x800);
    find("synch", module, "WaitOnAddress");
    find("synch", module, "WakeByAddressSingle");
    find("synch", module, "WakeByAddressAll");
    find("kernel32", GetModuleHandleA("kernel32.dll"), "WaitOnAddress");
    find("kernel32", GetModuleHandleA("kernel32.dll"), "WakeByAddressSingle");
    find("kernel32", GetModuleHandleA("kernel32.dll"), "WakeByAddressAll");
    wait_on = (WAIT_ON_ADDRESS)GetProcAddress(module, "WaitOnAddress");
    wake_one = (WAKE_BY_ADDRESS)GetProcAddress(module, "WakeByAddressSingle");
    wake_all = (WAKE_BY_ADDRESS)GetProcAddress(module, "WakeByAddressAll");
    one_size("one", 1);
    one_size("two", 2);
    one_size("four", 4);
    one_size("eight", 8);
    refused();
    wake_nobody();
    threads();
    faults();
    put("waitaddr: end\r\n");
    ExitProcess(42);
}
