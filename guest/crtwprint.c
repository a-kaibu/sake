/*
 * 広い字の書式つき書き出しの縦断シナリオ (msvcrt.dll): wprintf・fwprintf・vfwprintf。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使う翻訳単位の印 (CRT を結ばないので自分で置く)。 */
int _fltused = 0;

static void result(const char *name, int value) {
    fflush(stdout);
    put(name);
    line("", (DWORD)value);
    put(name);
    line(".errno", value < 0 ? (DWORD)*_errno() : 0);
}

static int through(FILE *stream, const unsigned short *format, ...) {
    va_list args;
    int value;
    va_start(args, format);
    value = vfwprintf(stream, format, args);
    va_end(args);
    return value;
}

static void console(void) {
    static const unsigned short text[] = {'w', 'i', 'd', 'e', ' ', '%', 's', ' ', '%', 'S', ' ', '%', 'c', '%', 'C', '\n', 0};
    static const unsigned short word[] = {'o', 'n', 'e', 0};
    static const unsigned short numbers[] = {'%', 'd', ' ', '%', '0', '6', 'x', ' ', '%', '-', '5', 'u', '|', '%', 'I', '6', '4', 'd',
                                             ' ', '%', '.', '3', 'f', ' ', '%', '%', '\n', 0};
    static const unsigned short high[] = {'a', 0xE9, 0xFF, '\n', 0};
    static const unsigned short beyond[] = {'a', 'b', 0x3042, 'c', '\n', 0};
    static const unsigned short beyond_char[] = {'[', '%', 'c', ']', '\n', 0};
    static const unsigned short beyond_string[] = {'[', '%', 's', ']', '\n', 0};
    static const unsigned short plain[] = {'p', 'l', 'a', 'i', 'n', '\n', 0};
    result("wprintf", wprintf(text, word, "two", 'x', 'y'));
    result("fwprintf", fwprintf(stdout, numbers, -12, 255, 7u, -1234567890123ll, 1.5));
    result("high", fwprintf(stdout, high));
    result("beyond", fwprintf(stdout, beyond));
    result("beyond.char", fwprintf(stdout, beyond_char, 0x3042));
    result("beyond.string", fwprintf(stdout, beyond_string, beyond));
    result("vfwprintf", through(stdout, plain));
}

static void hex_line(const char *name, const unsigned char *bytes, size_t length) {
    size_t i;
    put(name);
    line(".length", (DWORD)length);
    put(name);
    put(".bytes=");
    for (i = 0; i < length; i++) {
        char pair[3];
        pair[0] = "0123456789abcdef"[bytes[i] >> 4];
        pair[1] = "0123456789abcdef"[bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

static void file(const char *name, const char *mode) {
    static const unsigned short format[] = {'%', 'd', ':', '%', 's', '\n', 'x', '\r', '\n', 0};
    static const unsigned short word[] = {'a', 0xE9, 0};
    static const unsigned short far_text[] = {'q', 0x3042, 'r', 0};
    static unsigned char bytes[64];
    FILE *stream = fopen("crtwprint.tmp", mode);
    result(name, fwprintf(stream, format, 12, word));
    result("far", fwprintf(stream, far_text));
    fclose(stream);
    stream = fopen("crtwprint.tmp", "rb");
    hex_line(name, bytes, fread(bytes, 1, sizeof(bytes), stream));
    fclose(stream);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    console();
    file("text", "w");
    file("binary", "wb");
    exit(42);
}
