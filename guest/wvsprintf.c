/*
 * 引数の列の番地を受け取る書式の書き出し (user32 の wvsprintfA) の縦断シナリオ。体験版 0b71 はスクリプトの文字列をこれで作る。
 *
 * wsprintfA (guest/trialmisc.c) と同じ書式を、メモリに並べた引数で書かせる。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u

IMPORT int WINAPI wvsprintfA(char *out, LPCSTR format, const void *arguments);

static char text[256];

static void show(const char *label, LPCSTR format, const void *arguments) {
    DWORD i;
    int count;
    DWORD error;
    for (i = 0; i < sizeof text; i++) {
        ((volatile char *)text)[i] = '~';
    }
    SetLastError(MARK);
    count = wvsprintfA(text, format, arguments);
    error = GetLastError();
    put(label);
    put(" count=");
    put_hex((DWORD)count);
    put(" error=");
    put_hex(error);
    put(" after=");
    put_hex(text[count + 1] == '~');
    put(" [");
    put(text);
    put("]\r\n");
}

void entry(void) {
    static DWORD numbers[] = {0xFFFFFFFDu, 65535, 48879, 48879, 42, 'A'};
    static DWORD widths[] = {42, 42, 42};
    static const char *strings[] = {"abc", "abc", "abcdef", NULL};
    DWORD mixed[3];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    show("numbers", "%d %u %x %X %ld %c %%", numbers);
    show("widths", "[%5d][%-5d][%05d]", widths);
    show("strings", "[%5s][%-5s][%.3s][%s]", strings);
    mixed[0] = (DWORD)"name";
    mixed[1] = 7;
    mixed[2] = (DWORD)"tail";
    show("mixed", "%s%03d%s", mixed);
    show("plain", "plain", NULL);
    show("empty", "", NULL);
    ExitProcess(42);
}
