/*
 * FormatMessageA と FormatMessageW に、Windows に言語の資源が無い言語を渡したときの答えを問うゲスト。
 *
 * 英語版 Windows で日本語 (0x411) を渡すと、formatmsg では A 版 (先に呼ぶ) と W 版 (後に呼ぶ) で最後のエラーが
 * 違った。版で決まるのか、呼んだ順で決まるのかを、W 版を先にし、それぞれ二度呼んで確かめる。韓国語 (0x412)・
 * 中国語 (簡体字、0x804) も同じ並びで問う。各行の前に最後のエラーを 1234 にし、入れ物は 'Z' で埋めておく。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageA(DWORD flags, const void *source, DWORD id, DWORD language, char *buffer, DWORD size, void *arguments);
IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, WCHAR *buffer, DWORD size, void *arguments);

#define MARK 1234u
#define SYSTEM 0x3200u

static char bytes[64];
static WCHAR units[64];

static void show(const char *name, DWORD n, int touched) {
    DWORD error = GetLastError();
    put(name);
    put(" n=");
    put_hex(n);
    put(" error=");
    put_hex(error);
    put(touched ? " touched\r\n" : " untouched\r\n");
}

static void ask_a(const char *name, DWORD language) {
    DWORD n, i;
    int touched = 0;
    for (i = 0; i < 64; i++) {
        bytes[i] = 'Z';
    }
    SetLastError(MARK);
    n = FormatMessageA(SYSTEM, NULL, 2, language, bytes, 64, NULL);
    for (i = 0; i < 64; i++) {
        touched |= bytes[i] != 'Z';
    }
    show(name, n, touched);
}

static void ask_w(const char *name, DWORD language) {
    DWORD n, i;
    int touched = 0;
    for (i = 0; i < 64; i++) {
        units[i] = 'Z';
    }
    SetLastError(MARK);
    n = FormatMessageW(SYSTEM, NULL, 2, language, units, 64, NULL);
    for (i = 0; i < 64; i++) {
        touched |= units[i] != 'Z';
    }
    show(name, n, touched);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formatlang: start\r\n");
    ask_w("ja.w1", 0x411);
    ask_w("ja.w2", 0x411);
    ask_a("ja.a1", 0x411);
    ask_a("ja.a2", 0x411);
    ask_w("ja.w3", 0x411);
    ask_a("ko.a1", 0x412);
    ask_a("ko.a2", 0x412);
    ask_w("ko.w1", 0x412);
    ask_w("zh.w1", 0x804);
    ask_a("zh.a1", 0x804);
    put("formatlang: end\r\n");
    ExitProcess(42);
}
