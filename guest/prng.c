/*
 * ProcessPrng (rg.exe はハッシュの種を取る)。乱数は実行のたびに違うので、答えと、書いた範囲と、続けて取った二つが違うことを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI ProcessPrng(unsigned char *data, __SIZE_TYPE__ length);

#define MARK 1234u

static unsigned char first[101], second[101];

static int same(const unsigned char *a, const unsigned char *b, DWORD length) {
    DWORD i;
    for (i = 0; i < length; i++)
        if (a[i] != b[i]) return 0;
    return 1;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("prng: start\r\n");
    SetLastError(MARK);
    first[100] = 0x5A;
    second[100] = 0x5A;
    line("first", (DWORD)ProcessPrng(first, 100));
    line("second", (DWORD)ProcessPrng(second, 100));
    line("error", GetLastError());
    line("differ", (DWORD)!same(first, second, 100));
    line("end.kept", first[100] == 0x5A && second[100] == 0x5A);
    line("none", (DWORD)ProcessPrng(NULL, 0));
    put("prng: end\r\n");
    ExitProcess(42);
}
