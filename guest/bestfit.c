/*
 * 既定の変換 (旗 0 の WideCharToMultiByte) で、1252 の `?` 以外の一バイトになる、ASCII の他の UTF-16 の単位の全てと、そのバイト。
 *
 * 行は連続する単位の並び (初めの単位と、並んだバイト)。0x80 以上の全ての単位を試す (組になっていないサロゲートも)。
 * 終わりに、組のサロゲートの一文字のバイトの数とバイトを書く。
 */
#include "out.h"

IMPORT int WINAPI WideCharToMultiByte(unsigned int page, DWORD flags, const unsigned short *text, int length, char *bytes, int size, const char *fallback, int *used);

/* 組のサロゲート。 */
static void pair(unsigned short high, unsigned short low) {
    unsigned short text[2];
    unsigned char bytes[8] = {0};
    int length;
    int i;
    text[0] = high;
    text[1] = low;
    length = WideCharToMultiByte(1252, 0, text, 2, (char *)bytes, sizeof bytes, NULL, NULL);
    put("pair:");
    for (i = 0; i < length; i++) {
        put(" ");
        put_hex(bytes[i]);
    }
    put("\r\n");
}

void entry(void) {
    DWORD unit;
    DWORD next = 0;
    DWORD count = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bestfit: start\r\n");
    for (unit = 0x80; unit < 0x10000; unit++) {
        unsigned short text = (unsigned short)unit;
        unsigned char bytes[4] = {0, 0, 0, 0};
        int length = WideCharToMultiByte(1252, 0, &text, 1, (char *)bytes, sizeof bytes, NULL, NULL);
        if (length == 1 && bytes[0] == '?') {
            continue;
        }
        if (unit != next || count == 16) {
            if (next != 0) {
                put("\r\n");
            }
            put_hex(unit);
            put("=");
            count = 0;
        }
        put(" ");
        put_hex(length == 1 ? bytes[0] : 0xFFFFFFFFu);
        next = unit + 1;
        count++;
    }
    put("\r\n");
    pair(0xD800, 0xDC00);
    pair(0xD83D, 0xDE00);
    pair(0xDBFF, 0xDFFF);
    put("bestfit: end\r\n");
    ExitProcess(42);
}
