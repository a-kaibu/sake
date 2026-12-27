/*
 * x64 の wsprintfA・wsprintfW・wvsprintfA。引数はレジスタの四つ (出力と書式を含む) の先がスタックに積まれる。
 * 可変長の引数は一つ 8 バイトで、`%I` と `%p` は番地の幅になる。
 */
#include "answer.h"

IMPORT int __cdecl wsprintfA(char *buffer, const char *format, ...);
IMPORT int __cdecl wsprintfW(unsigned short *buffer, const unsigned short *format, ...);
IMPORT int WINAPI wvsprintfA(char *buffer, const char *format, __builtin_va_list arguments);

/* 引数の列の番地を渡す (呼び出し元が作る列)。 */
static int __cdecl listed(char *buffer, const char *format, ...) {
    __builtin_va_list arguments;
    int count;
    __builtin_va_start(arguments, format);
    count = wvsprintfA(buffer, format, arguments);
    __builtin_va_end(arguments);
    return count;
}

static void shown(const char *name, int count, const char *text) {
    put(name);
    put("=");
    put_hex((DWORD)count);
    put(" [");
    put(text);
    put("]\r\n");
}

static void shown_wide(const char *name, int count, const unsigned short *wide) {
    char text[256];
    int at;
    for (at = 0; at < 255 && wide[at] != 0; at++) {
        text[at] = (char)wide[at];
    }
    text[at] = 0;
    shown(name, count, text);
}

void entry(void) {
    static const unsigned short WIDE[] = {'w', 'i', 'd', 'e', 0};
    char buffer[256];
    unsigned short wide[256];
    int count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    count = wsprintfA(buffer, "%d %d", -5, 7);
    shown("registers", count, buffer);
    count = wsprintfA(buffer, "%d %u %x %X %08x %s %c %ls", -1, 0x80000000u, 0xabcu, 0xdefu, 5, "text", 'z', WIDE);
    shown("stack", count, buffer);
    count = wsprintfA(buffer, "%I64d %I64x %d %I32d %Id %Ix %d", -123456789012345ll, 0x123456789abcdefull, 42, 43, -123456789012345ll, 0xfedcba9876543210ull, 44);
    shown("sizes", count, buffer);
    count = wsprintfA(buffer, "[%p] %ld %hd", (void *)0x1234ABCD, -2, 0x18000);
    shown("pointer", count, buffer);
    count = wsprintfW(wide, (const unsigned short *)L"%d %s %hs %c %I64d %Iu %p", -3, WIDE, "narrow", 'q', 1ll << 40, 1ull << 41, (void *)0x10);
    shown_wide("wide", count, wide);
    count = listed(buffer, "%d %s %I64d %d", 1, "two", 3ll << 32, 4);
    shown("list", count, buffer);
    ExitProcess(42);
}
