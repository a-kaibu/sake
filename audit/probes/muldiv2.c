/*
 * 検査ゲスト: MulDiv の golden の外の数 (無作為の組と INT_MIN を含む組)。行: a b c 答え。
 */
#include "out.h"

IMPORT int WINAPI MulDiv(int number, int numerator, int denominator);

static DWORD state = 12345u;
static DWORD next(void) {
    state = state * 1103515245u + 12345u;
    return state;
}

static int pick(void) {
    DWORD r = next();
    DWORD kind = (r >> 28) & 7u;
    DWORD v = next() ^ (next() << 16);
    switch (kind) {
    case 0: return (int)0x80000000u;
    case 1: return (int)(v & 0xFFu) - 128;
    case 2: return (int)(v & 0xFFFFu) - 32768;
    case 3: return (int)(0x7FFFFFFFu - (v & 0xFu));
    case 4: return (int)(0x80000000u + (v & 0xFu));
    default: return (int)v;
    }
}

void entry(void) {
    DWORD n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (n = 0; n < 6000; n++) {
        int a = pick();
        int b = pick();
        int c = pick();
        put_hex((DWORD)a);
        put(" ");
        put_hex((DWORD)b);
        put(" ");
        put_hex((DWORD)c);
        put(" ");
        put_hex((DWORD)MulDiv(a, b, c));
        put("\r\n");
    }
    ExitProcess(42);
}
