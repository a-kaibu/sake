/*
 * x64 の msvcrt.dll の起動の部品の __except の式 (_XcptFilter): 合図の関数が無いとき・SIG_IGN・関数のあるときの答えと、
 * 関数が SIG_DFL へ戻ること。7-Zip の起動の部品が使う。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef void (*Handler)(int);

IMPORT int _XcptFilter(DWORD code, void *pointers);
IMPORT Handler signal(int number, Handler handler);

static void on_signal(int number) {
    line("signalled", (DWORD)number);
}

void entry(void) {
    static const DWORD codes[] = {0xC0000005u, 0xC000001Du, 0xC0000096u, 0xC0000091u, 0xE06D7363u};
    static const int numbers[] = {11, 4, 8};
    DWORD record[38] = {0};
    void *pointers[2] = {record, NULL};
    int i, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < (int)(sizeof codes / sizeof codes[0]); i++) {
        record[0] = codes[i];
        line("code", codes[i]);
        line("default", (DWORD)_XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            signal(numbers[n], (Handler)1);
        }
        line("ignored", (DWORD)_XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            signal(numbers[n], on_signal);
        }
        line("handled", (DWORD)_XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            line("left", signal(numbers[n], (Handler)0) != 0);
        }
    }
    ExitProcess(42);
}
