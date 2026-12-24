/*
 * 1252 の WideCharToMultiByte と MultiByteToWideChar: 旗・既定の文字・既定の文字を使ったかの答え・足りない入れ物・制御文字と代用の単位。
 *
 * 行は「何を=答え 最後のエラー 使ったか 書いた中身」。中身は、前もって 0xCC で埋めた入れ物の全て。
 */
#include "out.h"

IMPORT int WINAPI WideCharToMultiByte(unsigned int page, DWORD flags, const unsigned short *text, int length, char *bytes, int size, const char *fallback, int *used);
IMPORT int WINAPI MultiByteToWideChar(unsigned int page, DWORD flags, const char *text, int length, unsigned short *wide, int size);

/* 1252 の文字、似た文字 (U+0100・U+FF21)、どちらでもない文字 (U+3042)、結合する記号 (U+0301)、終わりの 0。 */
static const unsigned short MIXED[] = {'a', 0xE9, 0x20AC, 0x100, 0xFF21, 0x3042, 'e', 0x301, 0x2019, 0};
/* 表の文字だけ。 */
static const unsigned short PLAIN[] = {'a', 0xE9, 0x20AC, 0xFF, 0};
/* 似た文字だけ。 */
static const unsigned short NEAR[] = {'a', 0x100, 0xFF21, 0};
/* 組になった代用と、組にならない代用。 */
static const unsigned short PAIR[] = {'a', 0xD842, 0xDFB7, 'b', 0xD842, 'c', 0xDFB7, 0};
/* バイトの全て。 */
static char every[256];

/* 終わりの改行まで書く。 */
static void told(int result, const int *used, const unsigned char *bytes, DWORD count) {
    DWORD error = GetLastError(), i;
    put_hex((DWORD)result);
    put(" ");
    put_hex(error);
    if (used != NULL) {
        put(" used ");
        put_hex((DWORD)*used);
    }
    for (i = 0; i < count; i++) {
        put(i == 0 ? " : " : " ");
        put_hex(bytes[i]);
    }
    put("\r\n");
    SetLastError(0x1234);
}

/* `text` を、`room` バイトの入れ物へ旗 `flags` で変換する。 */
static void narrow(const char *what, unsigned int page, DWORD flags, const unsigned short *text, int length, int room, const char *fallback, int asks) {
    unsigned char bytes[16];
    int used = 0x55, i;
    for (i = 0; i < 16; i++) {
        bytes[i] = 0xCC;
    }
    put(what);
    put(" ");
    put_hex(flags);
    put(" ");
    put_hex((DWORD)room);
    put("=");
    i = WideCharToMultiByte(page, flags, text, length, room == 0 ? NULL : (char *)bytes, room, fallback, asks ? &used : NULL);
    told(i, asks ? &used : NULL, bytes, room == 0 ? 0 : 12);
}

/* バイトの列を UTF-16 にする。 */
static void widen(const char *what, unsigned int page, DWORD flags, const char *text, int length, int room) {
    unsigned short units[8];
    int i;
    for (i = 0; i < 8; i++) {
        units[i] = 0xCCCC;
    }
    put(what);
    put(" ");
    put_hex(flags);
    put(" ");
    put_hex((DWORD)room);
    put("=");
    i = MultiByteToWideChar(page, flags, text, length, room == 0 ? NULL : units, room);
    told(i, NULL, (const unsigned char *)units, room == 0 ? 0 : 16);
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x220, 0x400, 0x600, 0x480, 0x800, 0x80000000};
    static const DWORD WIDE_FLAGS[] = {0, 1, 2, 4, 8, 9, 10, 12, 0x10, 0x20, 0x40, 0x80, 0x100, 0x80000000};
    unsigned short units[512];
    DWORD i, k, count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0x1234);
    put("western: start\r\n");
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        /* 前に文字のある結合する記号は、合成する旗 (0x200) では別の決まりになる。 */
        const unsigned short *whole = FLAGS[i] & 0x200 ? NEAR : MIXED;
        narrow("mixed", 1252, FLAGS[i], whole, -1, 12, NULL, 1);
        narrow("plain", 1252, FLAGS[i], PLAIN, -1, 12, NULL, 1);
        narrow("near", 1252, FLAGS[i], NEAR, -1, 12, NULL, 1);
        narrow("mixed.size", 1252, FLAGS[i], whole, -1, 0, NULL, 1);
        narrow("mixed.unasked", 1252, FLAGS[i], whole, -1, 12, NULL, 0);
    }
    for (i = 1; i <= 4; i *= 2) {
        narrow("japanese", 932, i, PLAIN, -1, 12, NULL, 0);
    }
    narrow("fallback", 1252, 0, MIXED, -1, 12, "*x", 1);
    narrow("fallback", 1252, 0x400, MIXED, -1, 12, "*x", 1);
    narrow("fallback.empty", 1252, 0, MIXED, -1, 12, "", 1);
    narrow("fallback.high", 1252, 0, MIXED, -1, 12, "\xE9", 1);
    narrow("pair", 1252, 0, PAIR, -1, 12, NULL, 1);
    narrow("pair", 1252, 0x400, PAIR, -1, 12, NULL, 1);
    narrow("counted", 1252, 0, MIXED, 6, 12, NULL, 1);
    for (i = 1; i < 11; i++) {
        narrow("short", 1252, 0, MIXED, -1, (int)i, NULL, 1);
    }
    narrow("null", 1252, 0, NULL, -1, 12, NULL, 1);
    narrow("nothing", 1252, 0, MIXED, 0, 12, NULL, 1);
    narrow("negative", 1252, 0, MIXED, -1, -1, NULL, 1);
    narrow("negative.flags", 1252, 8, MIXED, -1, -1, NULL, 1);
    for (i = 0x80; i < 0xA0; i++) {
        unsigned short unit = (unsigned short)i;
        narrow("control", 1252, 0, &unit, 1, 1, NULL, 1);
        narrow("control", 1252, 0x400, &unit, 1, 1, NULL, 1);
    }
    for (i = 0; i < 256; i++) {
        every[i] = (char)i;
    }
    for (i = 0; i < sizeof WIDE_FLAGS / sizeof WIDE_FLAGS[0]; i++) {
        put("every ");
        put_hex(WIDE_FLAGS[i]);
        put("=");
        for (k = 0; k < 512; k++) {
            units[k] = 0xCCCC;
        }
        k = (DWORD)MultiByteToWideChar(1252, WIDE_FLAGS[i], every, 256, units, 512);
        count = k;
        put_hex(count);
        put(" ");
        put_hex(GetLastError());
        for (k = 0; k < count; k++) {
            if (units[k] != k) {
                put(k % 8 == 0 ? "\r\n   " : " ");
                put_hex(k);
                put(":");
                put_hex(units[k]);
            }
        }
        put("\r\n");
        SetLastError(0x1234);
        widen("text.size", 1252, WIDE_FLAGS[i], "a\xE9\x80", -1, 0);
        widen("text", 1252, WIDE_FLAGS[i], "a\xE9\x80", -1, 8);
        widen("text.hole", 1252, WIDE_FLAGS[i], "a\x81z", -1, 8);
    }
    for (i = 1; i < 6; i++) {
        widen("text.short", 1252, 0, "a\xE9\x80", -1, (int)i);
        widen("text.short", 1252, 2, "a\xE9\x80", -1, (int)i);
    }
    widen("text.torn", 1252, 2, "\xE9", 1, 1);
    widen("text.torn", 1252, 2, "\xE9z", 2, 1);
    widen("text.null", 1252, 0, NULL, -1, 8);
    widen("text.nothing", 1252, 0, "a", 0, 8);
    widen("text.negative", 1252, 0, "a", -1, -1);
    put("western: end\r\n");
    ExitProcess(42);
}
