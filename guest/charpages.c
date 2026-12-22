/*
 * コードページごとの先頭のバイトの縦断シナリオ (user32 の CharNextExA)。0 から 65535 の全てのコードページで、
 * 81 40 と A1 40 の文字列を進む数と最後のエラーを、同じ答えの続くコードページの範囲で書く
 * (始め>終わり:81 で進む数,A1 で進む数,エラー)。
 * lead.<コードページ>: 最後のエラーを変えないコードページごとに、次のバイトが 40 のときに 2 つ進むバイトの範囲
 * (無いコードページは書かない)。CharPrevExA で 2 つ戻るバイトが違えば prev.<コードページ> にその数を書く。
 */
#include "out.h"

IMPORT char *WINAPI CharNextExA(unsigned short page, const char *current, DWORD flags);
IMPORT char *WINAPI CharPrevExA(unsigned short page, const char *start, const char *current, DWORD flags);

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

static void leads(DWORD page) {
    char text[3] = {0, 0x40, 0};
    DWORD others = 0;
    DWORD start = 0x100;
    DWORD byte;
    BOOL named = FALSE;
    for (byte = 1; byte <= 0x100u; byte++) {
        BOOL lead = FALSE;
        if (byte < 0x100u) {
            text[0] = (char)byte;
            lead = CharNextExA((unsigned short)page, text, 0) == text + 2;
            others += (CharPrevExA((unsigned short)page, text, text + 2, 0) == text) != lead;
        }
        if (lead && start == 0x100u) {
            start = byte;
        }
        if (!lead && start != 0x100u) {
            if (!named) {
                put("lead.");
                put_unit(page);
                put("=");
                named = TRUE;
            }
            put_unit(start);
            put(">");
            put_unit(byte - 1);
            put(" ");
            start = 0x100;
        }
    }
    if (named) {
        put("\r\n");
    }
    if (others != 0) {
        put("prev.");
        put_unit(page);
        line("", others);
    }
}

void entry(void) {
    static const char low[] = "\x81\x40";
    static const char high[] = "\xA1\x40";
    DWORD page;
    DWORD start = 0;
    DWORD last = 0;
    DWORD count = 0;
    DWORD i;
    static unsigned short valid[0x10000];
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
        if ((value & 0xFFFFu) == MARK) {
            valid[count++] = (unsigned short)page;
        }
    }
    flush(start, 0xFFFFu, last);
    for (i = 0; i < count; i++) {
        leads(valid[i]);
    }
    ExitProcess(42);
}
