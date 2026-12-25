/*
 * ファイバーごとの記憶域の縦断シナリオ (kernel32 の FlsAlloc・FlsGetValue・FlsSetValue・FlsFree)。Visual C++
 * 2005 以降の C の実行時は起動で FlsAlloc に後始末の関数を渡し、スレッドごとの欄を FLS に置く。
 *
 * - 番号の並び、新しい番号の値と最後のエラー、値の出し入れ。
 * - FlsFree で後始末の関数が呼ばれるか (値が 0 のときと 0 でないとき、関数が NULL のとき)。
 * - 外の番号・放した番号の FlsGetValue・FlsSetValue・FlsFree。
 * - スレッドが終わるときの後始末 (呼ばれる回数と値と、呼ぶスレッド)。
 * - 取れる番号の数と、尽きたときの最後のエラー。
 * - プロセスの終わり (ExitProcess) に値の残る番号の後始末が呼ばれるか (後始末の関数が出力に書く)。
 */
#include "out.h"

typedef void (WINAPI *FLS_CALLBACK)(void *value);

IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT void *WINAPI FlsGetValue(DWORD index);
IMPORT void *WINAPI FlsGetValue2(DWORD index);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT BOOL WINAPI FlsFree(DWORD index);
IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD (WINAPI *start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

#define MARK 1234u
#define FLS_OUT_OF_INDEXES 0xFFFFFFFFu

static DWORD main_thread;
static DWORD calls;
static DWORD last_value;
static DWORD last_on_main;

static void WINAPI cleanup(void *value) {
    calls++;
    last_value = (DWORD)value;
    last_on_main = GetCurrentThreadId() == main_thread;
}

static void WINAPI at_exit(void *value) {
    line("exit.cleanup.value", (DWORD)value);
    line("exit.cleanup.on_main", GetCurrentThreadId() == main_thread);
}

static void calls_line(const char *name) {
    put(name);
    put(" calls=");
    put_hex(calls);
    put(" value=");
    put_hex(last_value);
    put(" on_main=");
    put_hex(last_on_main);
    put("\r\n");
    calls = 0;
    last_value = 0;
    last_on_main = 0;
}

static DWORD index_for_thread;

static DWORD WINAPI worker(void *parameter) {
    (void)parameter;
    FlsSetValue(index_for_thread, (void *)0x77u);
    return 5;
}

static DWORD indexes[5000];

static void alloc_line(const char *name, DWORD index) {
    put(name);
    put("=");
    put_hex(index);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void bool_line(const char *name, BOOL got) {
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD first, second, third, count, i;
    void *value;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fls: start\r\n");
    main_thread = GetCurrentThreadId();

    SetLastError(MARK);
    first = FlsAlloc(cleanup);
    alloc_line("alloc.first", first);
    SetLastError(MARK);
    second = FlsAlloc(NULL);
    alloc_line("alloc.second", second);
    SetLastError(MARK);
    value = FlsGetValue(first);
    alloc_line("get.fresh", (DWORD)value);
    SetLastError(MARK);
    value = FlsGetValue2(first);
    alloc_line("get2.fresh", (DWORD)value);
    SetLastError(MARK);
    bool_line("set.first", FlsSetValue(first, (void *)0x1111u));
    SetLastError(MARK);
    value = FlsGetValue(first);
    alloc_line("get.first", (DWORD)value);
    SetLastError(MARK);
    value = FlsGetValue2(first);
    alloc_line("get2.first", (DWORD)value);

    SetLastError(MARK);
    bool_line("free.first", FlsFree(first));
    calls_line("free.first.cleanup");
    SetLastError(MARK);
    value = FlsGetValue(first);
    alloc_line("get.freed", (DWORD)value);
    SetLastError(MARK);
    bool_line("set.freed", FlsSetValue(first, (void *)1));
    SetLastError(MARK);
    bool_line("free.again", FlsFree(first));

    SetLastError(MARK);
    third = FlsAlloc(cleanup);
    alloc_line("alloc.reused", third);
    SetLastError(MARK);
    value = FlsGetValue(third);
    alloc_line("get.reused", (DWORD)value);
    SetLastError(MARK);
    bool_line("free.zero_value", FlsFree(third));
    calls_line("free.zero_value.cleanup");

    FlsSetValue(second, (void *)0x2222u);
    SetLastError(MARK);
    bool_line("free.no_callback", FlsFree(second));

    SetLastError(MARK);
    value = FlsGetValue(0x0FFFFFFFu);
    alloc_line("get.outside", (DWORD)value);
    SetLastError(MARK);
    value = FlsGetValue2(0x0FFFFFFFu);
    alloc_line("get2.outside", (DWORD)value);
    SetLastError(MARK);
    bool_line("set.outside", FlsSetValue(0x0FFFFFFFu, (void *)1));
    SetLastError(MARK);
    bool_line("free.outside", FlsFree(0x0FFFFFFFu));
    SetLastError(MARK);
    bool_line("free.out_of_indexes", FlsFree(FLS_OUT_OF_INDEXES));

    index_for_thread = FlsAlloc(cleanup);
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    calls_line("thread.cleanup");
    FlsFree(index_for_thread);
    calls_line("thread.free.cleanup");

    count = 0;
    SetLastError(MARK);
    while (count < sizeof indexes / sizeof indexes[0]) {
        DWORD got = FlsAlloc(NULL);
        if (got == FLS_OUT_OF_INDEXES) {
            break;
        }
        indexes[count++] = got;
    }
    put("capacity.count=");
    put_hex(count);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    for (i = 0; i < count; i++) {
        FlsFree(indexes[i]);
    }
    SetLastError(MARK);
    first = FlsAlloc(cleanup);
    alloc_line("alloc.after_capacity", first);
    FlsFree(first);

    first = FlsAlloc(at_exit);
    FlsSetValue(first, (void *)0x3333u);
    put("fls: exit\r\n");
    ExitProcess(42);
}
