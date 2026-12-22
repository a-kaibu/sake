/*
 * 既定の変換 (旗 0 の WideCharToMultiByte) で、1252 の表に無いのに `?` 以外の一バイトになる UTF-16 の単位の全てと、そのバイト。
 *
 * 行は連続する単位の並び (初めの単位と、並んだバイト)。0x80 から 0x9f と、0x100 以上の全ての単位を試す。
 */
#include "out.h"

IMPORT int WINAPI WideCharToMultiByte(unsigned int page, DWORD flags, const unsigned short *text, int length, char *bytes, int size, const char *fallback, int *used);

void entry(void) {
    DWORD unit;
    DWORD next = 0;
    DWORD count = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bestfit: start\r\n");
    for (unit = 0x80; unit < 0x10000; unit = unit == 0x9f ? 0x100 : unit + 1) {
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
    put("\r\nbestfit: end\r\n");
    ExitProcess(42);
}
