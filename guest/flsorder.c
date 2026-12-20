/*
 * FlsAlloc が返す番号の決まり方を問うゲスト。放した番号がいつ、どの順で再び返るかを、値を置いた番号・
 * 放した後に値を置いた番号・値を置かない番号に分けて確かめる。各行は返った番号そのもの。
 */
#include "out.h"

typedef void (WINAPI *FLS_CALLBACK)(void *value);

IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT BOOL WINAPI FlsFree(DWORD index);

static void WINAPI cleanup(void *value) {
    (void)value;
}

static DWORD alloc_line(const char *name, FLS_CALLBACK callback) {
    DWORD got = FlsAlloc(callback);
    line(name, got);
    return got;
}

void entry(void) {
    DWORD a, b, c, d, e, f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flsorder: start\r\n");
    /* 値を置かずに放す (スレッドの FLS の欄はまだ無い)。 */
    a = alloc_line("plain.a", NULL);
    b = alloc_line("plain.b", NULL);
    FlsFree(a);
    c = alloc_line("plain.after_free_a", NULL);
    FlsFree(c);
    FlsFree(b);
    d = alloc_line("plain.after_free_all", NULL);
    FlsFree(d);
    /* 値を置いてから放す。 */
    a = alloc_line("valued.a", cleanup);
    FlsSetValue(a, (void *)5);
    b = alloc_line("valued.b", NULL);
    FlsFree(a);
    c = alloc_line("valued.after_free_a", NULL);
    d = alloc_line("valued.next", NULL);
    FlsFree(c);
    FlsFree(d);
    FlsFree(b);
    e = alloc_line("valued.after_free_all", NULL);
    FlsFree(e);
    /* 放した後に値を置く。 */
    a = alloc_line("late.a", NULL);
    b = alloc_line("late.b", NULL);
    FlsFree(a);
    FlsSetValue(a, (void *)7);
    c = alloc_line("late.after_set_freed", NULL);
    d = alloc_line("late.next", NULL);
    FlsSetValue(a, NULL);
    e = alloc_line("late.after_clear_freed", NULL);
    FlsFree(b);
    FlsFree(c);
    FlsFree(d);
    FlsFree(e);
    f = alloc_line("late.after_free_all", NULL);
    FlsFree(f);
    /* 三つ取り、真ん中、先頭の順に放す。 */
    a = alloc_line("three.a", NULL);
    b = alloc_line("three.b", NULL);
    c = alloc_line("three.c", NULL);
    FlsFree(b);
    d = alloc_line("three.after_free_b", NULL);
    FlsFree(a);
    e = alloc_line("three.after_free_a", NULL);
    f = alloc_line("three.next", NULL);
    FlsFree(c);
    FlsFree(d);
    FlsFree(e);
    FlsFree(f);
    put("flsorder: end\r\n");
    ExitProcess(42);
}
