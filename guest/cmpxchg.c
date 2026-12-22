/*
 * kernel32 の InterlockedCompareExchange を問うゲスト。先の語の値が比べる値と同じなら置き換え、答えは前の値。
 * 四の倍数でない番地と、同じでない場合も書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT LONG WINAPI InterlockedCompareExchange(volatile LONG *target, LONG value, LONG compare);

#define MARK 1234u

static void ask(const char *name, volatile LONG *target, LONG start, LONG value, LONG compare) {
    LONG got;
    *target = start;
    SetLastError(MARK);
    got = InterlockedCompareExchange(target, value, compare);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" now=");
    put_hex((DWORD)*target);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    static LONG words[3];
    volatile LONG *odd = (volatile LONG *)((char *)words + 1);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cmpxchg: start\r\n");
    ask("same", words, 5, 9, 5);
    ask("other", words, 5, 9, 6);
    ask("same.value", words, 5, 5, 5);
    ask("zero", words, 0, 1, 0);
    ask("negative", words, -1, 0x7FFFFFFF, -1);
    ask("sign", words, (LONG)0x80000000u, 1, 0);
    ask("odd.same", odd, 0x12345678, -3, 0x12345678);
    ask("odd.other", odd, 0x12345678, -3, 0x12345679);
    put("cmpxchg: end\r\n");
    ExitProcess(42);
}
