/*
 * スレッドごとの記憶域の番号の縦断シナリオ (kernel32 の TlsAlloc・TlsFree・TlsGetValue・TlsSetValue):
 *
 * - 新しい番号の値は 0。TlsGetValue は成功でも最後のエラーを 0 にする。
 * - 値はスレッドごと: 新しいスレッドの値は 0 から始まり、書いても他のスレッドの値は変わらない。
 * - TlsFree の後に取り直した番号の値は、どのスレッドでも 0。二度目の TlsFree は失敗する。
 * - 1088 以上の番号は ERROR_INVALID_PARAMETER。番号を使い切ると TLS_OUT_OF_INDEXES と
 *   ERROR_NOT_ENOUGH_MEMORY。番号 64 からの値も、書く前は 0 で、スレッドごと。
 *
 * 番号の値そのもの (システムの DLL が先に取る数で変わる) は書かない。使い切っている間は
 * 何も書かず (書き出しの途中で番号が要るかもしれないため)、結果を覚えて最後に書く。
 */
#include "out.h"

#define OUT_OF_INDEXES 0xFFFFFFFFu
#define ALL 1088

static DWORD shared_index;
static DWORD seen_fresh, seen_own, seen_error;

static DWORD WINAPI other(LPVOID parameter) {
    (void)parameter;
    SetLastError(0x1234u);
    seen_fresh = (DWORD)TlsGetValue(shared_index);
    seen_error = GetLastError();
    TlsSetValue(shared_index, (LPVOID)0x77u);
    seen_own = (DWORD)TlsGetValue(shared_index);
    return 0;
}

/* 番号 index を別のスレッドで読み書きし、その結果を名前 prefix の行で書く。 */
static void in_other_thread(const char *fresh, const char *own, const char *error, DWORD index) {
    HANDLE thread;
    shared_index = index;
    thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    line(fresh, seen_fresh);
    line(own, seen_own);
    line(error, seen_error);
}

static DWORD taken[ALL];

static void exhaust(void) {
    DWORD count = 0, failed_error = 0, high = OUT_OF_INDEXES, last;
    DWORD high_fresh, high_fresh_error, high_set, high_get, high_free, high_again, high_after;
    DWORD i;
    for (;;) {
        last = TlsAlloc();
        if (last == OUT_OF_INDEXES) {
            failed_error = GetLastError();
            break;
        }
        if (count >= ALL) {
            break;
        }
        taken[count++] = last;
        if (last >= 64 && high == OUT_OF_INDEXES) {
            high = last;
        }
    }
    SetLastError(0x1234u);
    high_fresh = (DWORD)TlsGetValue(high);
    high_fresh_error = GetLastError();
    high_set = (DWORD)TlsSetValue(high, (LPVOID)0x99u);
    high_get = (DWORD)TlsGetValue(high);
    high_free = (DWORD)TlsFree(high);
    high_again = TlsAlloc();
    high_after = (DWORD)TlsGetValue(high_again);
    for (i = 0; i < count; i++) {
        TlsFree(taken[i]);
    }
    line("exhaust.failed", (DWORD)(last == OUT_OF_INDEXES));
    line("exhaust.error", failed_error);
    line("exhaust.below_all", (DWORD)(count <= ALL));
    line("high.found", (DWORD)(high != OUT_OF_INDEXES && high < ALL));
    line("high.fresh", high_fresh);
    line("high.fresh.error", high_fresh_error);
    line("high.set", high_set);
    line("high.get", high_get);
    line("high.free", high_free);
    line("high.reuse.same", (DWORD)(high_again == high));
    line("high.reuse.value", high_after);
}

static void high_in_threads(void) {
    DWORD index = OUT_OF_INDEXES, i, count = 0;
    for (i = 0; i < ALL; i++) {
        DWORD got = TlsAlloc();
        if (got == OUT_OF_INDEXES) {
            break;
        }
        taken[count++] = got;
        if (got >= 64) {
            index = got;
            break;
        }
    }
    TlsSetValue(index, (LPVOID)0x5Au);
    in_other_thread("high.thread.fresh", "high.thread.own", "high.thread.error", index);
    line("high.thread.mine", (DWORD)TlsGetValue(index));
    for (i = 0; i < count; i++) {
        TlsFree(taken[i]);
    }
}

void entry(void) {
    DWORD a, b, c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("slots: start\r\n");
    a = TlsAlloc();
    line("alloc.ok", (DWORD)(a != OUT_OF_INDEXES));
    line("alloc.direct", (DWORD)(a < 64));
    SetLastError(0x1234u);
    line("get.fresh", (DWORD)TlsGetValue(a));
    line("get.fresh.error", GetLastError());
    line("set.ok", (DWORD)TlsSetValue(a, (LPVOID)0x5A5Au));
    SetLastError(0x1234u);
    line("get.set", (DWORD)TlsGetValue(a));
    line("get.set.error", GetLastError());
    b = TlsAlloc();
    line("alloc.distinct", (DWORD)(b != a && b != OUT_OF_INDEXES));
    in_other_thread("thread.fresh", "thread.own", "thread.error", a);
    line("thread.mine", (DWORD)TlsGetValue(a));
    line("free.ok", (DWORD)TlsFree(a));
    SetLastError(0);
    line("free.again", (DWORD)TlsFree(a));
    line("free.again.error", GetLastError());
    c = TlsAlloc();
    line("reuse.same", (DWORD)(c == a));
    line("reuse.value", (DWORD)TlsGetValue(c));
    TlsFree(c);
    TlsFree(b);
    SetLastError(0);
    line("get.out_of_range", (DWORD)TlsGetValue(ALL));
    line("get.out_of_range.error", GetLastError());
    SetLastError(0);
    line("set.out_of_range", (DWORD)TlsSetValue(ALL, (LPVOID)1));
    line("set.out_of_range.error", GetLastError());
    SetLastError(0);
    line("free.out_of_range", (DWORD)TlsFree(ALL));
    line("free.out_of_range.error", GetLastError());
    exhaust();
    high_in_threads();
    put("slots: done\r\n");
    ExitProcess(42);
}
