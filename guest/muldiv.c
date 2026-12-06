/*
 * MulDiv の縦断シナリオ (kernel32)。吉里吉里2 (VCL のフォントの大きさ) は MulDiv で画面の DPI へ変える。
 *
 * - 数の組 (0、±1、±2、±3、±7、±96、±72、12345、0x10000、0x7FFFFFFF、-0x7FFFFFFF、0x80000000) の全ての
 *   a・b・c で MulDiv(a, b, c)。行ごとに a と b を書き、c の順に答えを並べる (丸め、0 での割り算、あふれ)。
 * - 0 での割り算とあふれの後の最後のエラー。
 */
#include "out.h"

IMPORT int WINAPI MulDiv(int number, int numerator, int denominator);

#define MARK 1234u
#define COUNT 19

static const int values[COUNT] = {0, 1, -1, 2, -2, 3, -3, 7, -7, 96, -96, 72, -72, 12345, 0x10000, 0x7FFFFFFF, -0x7FFFFFFF, (int)0x80000000u, 5};

void entry(void) {
    int a;
    int b;
    int c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (a = 0; a < COUNT; a++) {
        for (b = 0; b < COUNT; b++) {
            put("muldiv.");
            put_hex((DWORD)values[a]);
            put(".");
            put_hex((DWORD)values[b]);
            put(":");
            for (c = 0; c < COUNT; c++) {
                put(" ");
                put_hex((DWORD)MulDiv(values[a], values[b], values[c]));
            }
            put("\r\n");
        }
    }
    SetLastError(MARK);
    line("zero", (DWORD)MulDiv(5, 7, 0));
    line("zero.error", GetLastError());
    SetLastError(MARK);
    line("overflow", (DWORD)MulDiv(0x7FFFFFFF, 0x7FFFFFFF, 1));
    line("overflow.error", GetLastError());
    put("muldiv: exit\r\n");
    ExitProcess(42);
}
