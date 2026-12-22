/*
 * GetTempPathW の書く範囲 (体験版 35b2)。入れ物の全体を `#` で埋め、大きさごとに答え・最後のエラー (前に 1234)・
 * 書いた文字 (0 は `$`、初めの 24 文字)・最後に変わった単位の次の番号を書く。
 *
 * TMP の値は、区切りで終わらない "C:\Sake"、終わる "C:\Sake\"、書き方を直す "c:/Sake/Inner"、完全な名前の方が短い "C:\Sake\.\."。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT DWORD WINAPI GetTempPathW(DWORD size, WCHAR *buffer);

#define BIG 700u

static WCHAR wide[BIG];

static void ask(DWORD size) {
    char text[25];
    DWORD i, got, error, last = 0;
    for (i = 0; i < BIG; i++) {
        wide[i] = 0x23;
    }
    SetLastError(1234u);
    got = GetTempPathW(size, wide);
    error = GetLastError();
    for (i = 0; i < BIG; i++) {
        if (wide[i] != 0x23) {
            last = i + 1;
        }
    }
    for (i = 0; i < 24 && wide[i] != 0x23; i++) {
        text[i] = wide[i] == 0 ? '$' : (char)wide[i];
    }
    text[i] = 0;
    put("  size=");
    put_hex(size);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" last=");
    put_hex(last);
    put(" text=");
    put(text);
    put("\r\n");
}

static void value(const char *text) {
    static const DWORD sizes[] = {0, 1, 2, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 100, 259, 260, 261, 262, 300, 600};
    DWORD i;
    SetEnvironmentVariableA("TMP", text);
    put(text);
    put(":\r\n");
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        ask(sizes[i]);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("temppathw: start\r\n");
    value("C:\\Sake");
    value("C:\\Sake\\");
    value("c:/Sake/Inner");
    value("C:\\Sake\\.\\.");
    put("temppathw: end\r\n");
    ExitProcess(42);
}
