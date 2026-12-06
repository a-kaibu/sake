/*
 * ワイド文字の環境の縦断シナリオ (kernel32 の GetEnvironmentStringsW・FreeEnvironmentStringsW)。MSVC の
 * C 実行時ライブラリは起動で GetEnvironmentStringsW を読み、WideCharToMultiByte で変えてから
 * FreeEnvironmentStringsW で返す。
 *
 * - GetEnvironmentStringsW の値が 0 でなく、2 バイトの境か。最後のエラー。
 * - 中身が GetEnvironmentStringsA と同じ変数の列か (全て ASCII の変数について、文字ごとに比べる)。
 *   変数の数と、二つ目の 0 で終わること。
 * - 二度の GetEnvironmentStringsW が別の写しか。FreeEnvironmentStringsW の値と最後のエラー。
 *
 * 環境の中身は実行する所で違うので書かない。各行の前に最後のエラーを 1234 にする。同じ実行ファイルを
 * Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT char *WINAPI GetEnvironmentStringsA(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsA(char *block);
IMPORT WCHAR *WINAPI GetEnvironmentStringsW(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsW(WCHAR *block);

#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    char *narrow;
    WCHAR *wide;
    WCHAR *again;
    DWORD i = 0;
    DWORD j = 0;
    DWORD count = 0;
    DWORD differ = 0;
    DWORD ascii = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("envw: start\r\n");
    SetLastError(MARK);
    wide = GetEnvironmentStringsW();
    result("get.nonzero", wide != NULL);
    line("get.align", (DWORD)wide & 1u);
    narrow = GetEnvironmentStringsA();
    for (;;) {
        if (wide[j] >= 0x80) {
            ascii = 0;
        }
        if ((WCHAR)(unsigned char)narrow[i] != wide[j]) {
            differ++;
        }
        if (wide[j] == 0) {
            count++;
            if (wide[j + 1] == 0) {
                break;
            }
        }
        i++;
        j++;
    }
    line("ascii", ascii);
    line("differ", ascii ? differ : 0);
    line("narrow.end", narrow[i + 1] == 0);
    line("nonempty", count > 0);
    SetLastError(MARK);
    again = GetEnvironmentStringsW();
    result("again.nonzero", again != NULL);
    line("again.copy", again != wide);
    SetLastError(MARK);
    result("free", (DWORD)FreeEnvironmentStringsW(wide));
    SetLastError(MARK);
    result("free.again", (DWORD)FreeEnvironmentStringsW(again));
    FreeEnvironmentStringsA(narrow);
    put("envw: exit\r\n");
    ExitProcess(42);
}
