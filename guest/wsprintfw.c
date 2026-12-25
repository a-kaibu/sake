/*
 * wsprintfW (user32) の書式の縦断シナリオ。guest/trialmisc.c の wsprintfA と同じ書式を W 版で書き、書いた単位の数・書いた単位・
 * 終わりの 0 の後ろが変わらないかと、最後のエラー (前に 1234 にする) を書く。最初の呼び出しはこのプロセスで最初の user32 の呼び出し。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;
IMPORT int __cdecl wsprintfW(unsigned short *out, LPCWSTR format, ...);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static unsigned short text[128];

static void fill(void) {
    int i;
    for (i = 0; i < 128; i++) {
        text[i] = 0xEEEE;
    }
    SetLastError(MARK);
}

static void printed(const char *name, int count) {
    DWORD error = GetLastError();
    int i;
    put(name);
    put(" count=");
    put_hex((DWORD)count);
    put(" error=");
    put_hex(error);
    put(" units=");
    for (i = 0; i < 128 && text[i] != 0; i++) {
        if (text[i] > 0x20 && text[i] < 0x7F) {
            char one[2];
            one[0] = (char)text[i];
            one[1] = 0;
            put(one);
        } else {
            put("<");
            put_hex(text[i]);
            put(">");
        }
    }
    put(" kept=");
    put_hex(i < 127 && text[i + 1] == 0xEEEE);
    put("\r\n");
    fill();
}

void entry(void) {
    DWORD metrics;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wsprintfw: start\r\n");
    fill();
    printed("trial.name", wsprintfW(text, L"%s_head", L"\x3055\x3051"));
    printed("trial.number", wsprintfW(text, L"voice%02d", 7));
    printed("trial.number3", wsprintfW(text, L"voice%02d", 123));
    printed("trial.path", wsprintfW(text, L"%s\\%s", L"C:\\\x4F53\x9A13\x7248", L"a.bsa"));
    printed("int", wsprintfW(text, L"%d|%i|%u", -12, 34, 0xFFFFFFFFu));
    printed("width", wsprintfW(text, L"[%5d][%-5d][%05d][%+d][% d]", 42, 42, 42, 42, 42));
    printed("hex", wsprintfW(text, L"%x|%X|%08lX|%#x|%#X|%lx", 0xBEEFu, 0xBEEFu, 0xABCu, 0x1Fu, 0x1Fu, 0xFFFFFFFFu));
    printed("text", wsprintfW(text, L"%s|%.3s|%6s|%-6s|%c|%%", L"hello", L"hello", L"abc", L"abc", 'Z'));
    printed("wide", wsprintfW(text, L"%c|%.1s|%4s|\x7248", 0x3055, L"\x3055\x3051", L"\x3055\x3051"));
    printed("null", wsprintfW(text, L"[%s]", (LPCWSTR)NULL));
    printed("long", wsprintfW(text, L"%ld|%lu|%hd|%hu", -5L, 7UL, -3, 65535));
    printed("unknown", wsprintfW(text, L"[%q][%5][%\x3055]"));
    printed("empty", wsprintfW(text, L""));
    SetLastError(1234);
    metrics = (DWORD)(GetSystemMetrics(0) > 0);
    error = GetLastError();
    line("metrics", metrics);
    line("metrics.error", error);
    put("wsprintfw: end\r\n");
    ExitProcess(42);
}
