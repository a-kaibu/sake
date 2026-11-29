/*
 * 地域の情報の縦断シナリオ (kernel32 の GetLocaleInfoA):
 *
 * - 英語 (米国)・日本語 (日本)・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT の、言語の番号・OEM と
 *   ANSI と Mac のコードページ・ISO の言語と国の名前・英語の言語と国の名前・言語の略称。長さ 0 の
 *   問い合わせと、32 バイトの入れ物への書き込み。
 * - 足りない入れ物 (書いた中身も)、LOCALE_RETURN_NUMBER と LOCALE_NOUSEROVERRIDE。
 *
 * Windows 実機 (CI、英語) と比べるときは sake を 1252 の設定で動かす。
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 */
#include "out.h"

IMPORT int WINAPI GetLocaleInfoA(DWORD locale, DWORD type, char *data, int len);

#define MARK 1234u
#define LOCALE_RETURN_NUMBER 0x20000000u
#define LOCALE_NOUSEROVERRIDE 0x80000000u

static void put_bytes(const char *bytes, int len) {
    static const char digits[] = "0123456789abcdef";
    int i;
    for (i = 0; i < len; i++) {
        char pair[3];
        pair[0] = digits[((unsigned char)bytes[i]) >> 4];
        pair[1] = digits[((unsigned char)bytes[i]) & 0xFu];
        pair[2] = 0;
        put(pair);
    }
}

static void query(const char *name, DWORD locale, DWORD type, int len) {
    char data[32];
    int got;
    int i;
    for (i = 0; i < 32; i++) {
        data[i] = (char)0xCC;
    }
    SetLastError(MARK);
    got = GetLocaleInfoA(locale, type, len == 0 ? NULL : data, len);
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    if (len != 0) {
        put(" data=");
        put_bytes(data, 12);
    }
    put("\r\n");
}

static void locale(const char *name, DWORD id) {
    static const DWORD TYPES[] = {0x0001, 0x000B, 0x1004, 0x1011, 0x0059, 0x005A, 0x1001, 0x1002, 0x0003};
    static const char *const NAMES[] = {"ilanguage", "oemcp", "ansicp", "maccp", "iso639", "iso3166", "englanguage", "engcountry", "abbrevlang"};
    int i;
    for (i = 0; i < 9; i++) {
        char label[64];
        int at = 0;
        const char *part;
        for (part = name; *part; part++) {
            label[at++] = *part;
        }
        label[at++] = '.';
        for (part = NAMES[i]; *part; part++) {
            label[at++] = *part;
        }
        label[at] = 0;
        query(label, id, TYPES[i], 0);
        label[at++] = '.';
        label[at++] = 'w';
        label[at] = 0;
        query(label, id, TYPES[i], 32);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("nls: start\r\n");
    locale("en", 0x0409);
    locale("ja", 0x0411);
    locale("user", 0x0400);
    locale("system", 0x0800);
    query("short.ansicp", 0x0409, 0x1004, 2);
    query("exact.ansicp", 0x0409, 0x1004, 5);
    query("number.ansicp", 0x0409, 0x1004 | LOCALE_RETURN_NUMBER, 4);
    query("number.ansicp.len0", 0x0409, 0x1004 | LOCALE_RETURN_NUMBER, 0);
    query("number.short", 0x0409, 0x1004 | LOCALE_RETURN_NUMBER, 2);
    query("number.ilanguage", 0x0411, 0x0001 | LOCALE_RETURN_NUMBER, 4);
    query("nooverride.ansicp", 0x0411, 0x1004 | LOCALE_NOUSEROVERRIDE, 32);
    put("nls: exit\r\n");
    ExitProcess(42);
}
