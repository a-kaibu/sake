/*
 * 地域の情報の表の縦断シナリオ (kernel32 の GetThreadLocale・GetUserDefaultLCID・GetUserDefaultLocaleName・
 * GetSystemDefaultLangID・GetSystemDefaultLCID と、GetLocaleInfoA の種類ごとの値):
 *
 * - スレッド・利用者・システムの既定の地域。
 * - 英語 (米国) と日本語 (日本) の、種類 0x0001-0x007F と 0x1001-0x101F の値 (A 版は地域の ANSI
 *   コードページで書く)。無い種類は 0 と最後のエラー。
 *
 * Windows 実機 (CI、英語) と比べるときは sake を 1252 の設定で動かす。
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラー、書いた中身を 16 進で書く。
 */
#include "out.h"

IMPORT int WINAPI GetLocaleInfoA(DWORD locale, DWORD type, char *data, int len);
IMPORT DWORD WINAPI GetThreadLocale(void);
IMPORT DWORD WINAPI GetUserDefaultLCID(void);
IMPORT int WINAPI GetUserDefaultLocaleName(unsigned short *name, int size);
IMPORT unsigned short WINAPI GetSystemDefaultLangID(void);
IMPORT DWORD WINAPI GetSystemDefaultLCID(void);

#define MARK 1234u

/* GetUserDefaultLocaleName(名前, size) の答えと最後のエラーと、書いた単位 (ASCII、0x2323 で埋めた 8 単位)。 */
static void locale_name(const char *label, int size, int null_buffer) {
    static unsigned short name[16];
    int i;
    int got;
    for (i = 0; i < 16; i++) {
        name[i] = 0x2323u;
    }
    SetLastError(MARK);
    got = GetUserDefaultLocaleName(null_buffer ? 0 : name, size);
    put(label);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" units=");
    for (i = 0; i < 8; i++) {
        put(i == 0 ? "" : ",");
        put_hex(name[i]);
    }
    put("\r\n");
}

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

static void query(const char *name, DWORD locale, DWORD type) {
    char data[256];
    int got;
    DWORD error;
    SetLastError(MARK);
    got = GetLocaleInfoA(locale, type, data, sizeof data);
    error = GetLastError();
    put(name);
    put(".");
    put_hex(type);
    put("=");
    put_hex((DWORD)got);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    if (got > 0) {
        put(" data=");
        put_bytes(data, got);
    }
    put("\r\n");
}

static void table(const char *name, DWORD locale) {
    DWORD type;
    for (type = 0x0001; type <= 0x007F; type++) {
        query(name, locale, type);
    }
    for (type = 0x1001; type <= 0x101F; type++) {
        query(name, locale, type);
    }
}

void entry(void) {
    DWORD value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcdump: start\r\n");
    SetLastError(MARK);
    value = GetThreadLocale();
    line("thread", value);
    line("thread.error", GetLastError());
    SetLastError(MARK);
    value = GetUserDefaultLCID();
    line("user", value);
    line("user.error", GetLastError());
    SetLastError(MARK);
    value = GetSystemDefaultLangID();
    line("system", value);
    line("system.error", GetLastError());
    SetLastError(MARK);
    value = GetSystemDefaultLCID();
    line("system_lcid", value);
    line("system_lcid.error", GetLastError());
    locale_name("user_name", 16, 0);
    locale_name("user_name.exact", 6, 0);
    locale_name("user_name.short", 5, 0);
    locale_name("user_name.zero", 0, 0);
    locale_name("user_name.null_zero", 0, 1);
    table("en", 0x0409);
    table("ja", 0x0411);
    put("lcdump: exit\r\n");
    ExitProcess(42);
}
