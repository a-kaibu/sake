/*
 * コードページごとの先頭のバイトの縦断シナリオ (user32 の CharNextExA)。0 から 65535 の全てのコードページで、
 * 81 40 と A1 40 の文字列を進む数と最後のエラーを、同じ答えの続くコードページの範囲で書く
 * (始め>終わり:81 で進む数,A1 で進む数,エラー)。
 */
#include "out.h"

IMPORT char *WINAPI CharNextExA(unsigned short page, const char *current, DWORD flags);

#define MARK 1234u

static void put_unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[5];
    int i;
    for (i = 0; i < 4; i++) {
        text[i] = digits[(value >> (12 - 4 * i)) & 0xFu];
    }
    text[4] = 0;
    put(text);
}

static void flush(DWORD start, DWORD end, DWORD value) {
    put_unit(start);
    put(">");
    put_unit(end);
    put(":");
    put_unit(value >> 20);
    put(",");
    put_unit((value >> 16) & 0xFu);
    put(",");
    put_unit(value & 0xFFFFu);
    put("\r\n");
}

void entry(void) {
    static const char low[] = "\x81\x40";
    static const char high[] = "\xA1\x40";
    DWORD page;
    DWORD start = 0;
    DWORD last = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (page = 0; page < 0x10000u; page++) {
        DWORD value;
        SetLastError(MARK);
        value = (DWORD)(CharNextExA((unsigned short)page, low, 0) - low) << 20;
        value |= (DWORD)(CharNextExA((unsigned short)page, high, 0) - high) << 16;
        value |= GetLastError();
        if (page != 0 && value != last) {
            flush(start, page - 1, last);
            start = page;
        }
        last = value;
    }
    flush(start, 0xFFFFu, last);
    ExitProcess(42);
}
