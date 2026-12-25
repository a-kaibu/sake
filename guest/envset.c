/*
 * 環境変数を入れる関数 (kernel32 の SetEnvironmentVariableA・W) と、入れた値を A と W で読むゲスト。
 *
 * - set.*: 答えと最後のエラー (呼ぶ前は 1234)。
 * - get.*: A と W の答え、最後のエラー、大きさ 8 の入れ物に書いた単位 (16 進)。
 * - block.*: GetEnvironmentStringsW の、このゲストが入れた項目 (SAKEW・SAKEX・SAKEÉ で始まる)。
 * - long.*: 名前 `SAKELONG` の値の長さごとの、A と W の SetEnvironmentVariable と、読んだ長さ。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT BOOL WINAPI SetEnvironmentVariableW(const WCHAR *name, const WCHAR *value);
IMPORT DWORD WINAPI GetEnvironmentVariableA(const char *name, char *buffer, DWORD size);
IMPORT DWORD WINAPI GetEnvironmentVariableW(const WCHAR *name, WCHAR *buffer, DWORD size);
IMPORT WCHAR *WINAPI GetEnvironmentStringsW(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsW(WCHAR *block);

#define MARK 1234u
#define LONGEST 40000u

static WCHAR long_wide[LONGEST];
static char long_narrow[LONGEST];

static void report(const char *label, DWORD value) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
}

static void set_a(const char *label, const char *name, const char *value) {
    SetLastError(MARK);
    report(label, (DWORD)SetEnvironmentVariableA(name, value));
    put("\r\n");
}

static void set_w(const char *label, const WCHAR *name, const WCHAR *value) {
    SetLastError(MARK);
    report(label, (DWORD)SetEnvironmentVariableW(name, value));
    put("\r\n");
}

static void get_both(const char *label, const char *narrow_name, const WCHAR *wide_name) {
    char narrow[8];
    WCHAR wide[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        narrow[i] = '#';
        wide[i] = '#';
    }
    put(label);
    SetLastError(MARK);
    report(" a", GetEnvironmentVariableA(narrow_name, narrow, 8));
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex((unsigned char)narrow[i]);
    }
    SetLastError(MARK);
    report(" w", GetEnvironmentVariableW(wide_name, wide, 8));
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(wide[i]);
    }
    put("\r\n");
}

static void block(const char *label) {
    WCHAR *strings = GetEnvironmentStringsW();
    const WCHAR *at;
    put(label);
    for (at = strings; *at != 0; at++) {
        /* このゲストの変数だけを書く (CI の環境には SAKE_ で始まる変数がある)。 */
        if (at[0] == 'S' && at[1] == 'A' && at[2] == 'K' && at[3] == 'E' && (at[4] == 'W' || at[4] == 'X' || at[4] == 0xC9 || at[4] == 0xE9)) {
            put(" [");
            for (; *at != 0; at++) {
                put_hex(*at);
                put(" ");
            }
            put("]");
        } else {
            while (*at != 0) {
                at++;
            }
        }
    }
    put("\r\n");
    FreeEnvironmentStringsW(strings);
}

static const WCHAR EXOTIC[] = {0x3042, 'z', 0};
static const WCHAR EXOTIC_NAME[] = {'S', 'A', 'K', 'E', 'X', 0x3042, 0};
static const WCHAR MARKED_NAME[] = {'S', 'A', 'K', 'E', 'X', '?', 0};
static const WCHAR ACCENT[] = {'S', 'A', 'K', 'E', 0xC9, 0};
static const WCHAR ACCENT_LOWER[] = {'S', 'A', 'K', 'E', 0xE9, 0};
static const WCHAR WIDE_ONE[] = {'S', 'A', 'K', 'E', 'W', 0};
static const WCHAR EMPTY[] = {0};
static const WCHAR EQUALS[] = {'S', 'A', '=', 'K', 0};
static const WCHAR HIDDEN[] = {'=', 'S', 'A', 'K', 'E', 0};
static const WCHAR ONE[] = {'1', 0};

static void names(void) {
    set_w("set.wide", WIDE_ONE, EXOTIC);
    get_both("get.wide", "SAKEW", WIDE_ONE);
    set_w("set.exotic_name", EXOTIC_NAME, ONE);
    get_both("get.exotic_name", "SAKEX?", EXOTIC_NAME);
    get_both("get.marked_name", "SAKEX?", MARKED_NAME);
    set_a("set.marked", "SAKEX?", "2");
    get_both("get.marked_after", "SAKEX?", EXOTIC_NAME);
    set_w("set.accent", ACCENT, ONE);
    get_both("get.accent_lower", "sake\xE9", ACCENT_LOWER);
    set_a("set.accent_lower", "sake\xE9", "3");
    get_both("get.accent_upper", "SAKE\xC9", ACCENT);
    block("block.all");
    set_a("set.over_wide", "SAKEW", "plain");
    get_both("get.over_wide", "SAKEW", WIDE_ONE);
    set_w("set.over_narrow", WIDE_ONE, EXOTIC);
    get_both("get.over_narrow", "sakew", WIDE_ONE);
    set_w("set.delete_exotic", EXOTIC_NAME, (const WCHAR *)0);
    get_both("get.delete_exotic", "SAKEX?", EXOTIC_NAME);
    set_w("set.delete_missing", EXOTIC_NAME, (const WCHAR *)0);
    set_w("set.empty_name", EMPTY, ONE);
    set_w("set.equals", EQUALS, ONE);
    set_w("set.hidden", HIDDEN, ONE);
    set_w("set.empty_value", WIDE_ONE, EMPTY);
    get_both("get.empty_value", "SAKEW", WIDE_ONE);
    block("block.end");
}

static void one_long(const char *kind, DWORD length, int wide) {
    static const WCHAR name[] = {'S', 'A', 'K', 'E', 'L', 'O', 'N', 'G', 0};
    DWORD i;
    DWORD got_a;
    DWORD got_w;
    for (i = 0; i < length; i++) {
        long_wide[i] = 'a';
        long_narrow[i] = 'a';
    }
    long_wide[length] = 0;
    long_narrow[length] = 0;
    put(kind);
    put_hex(length);
    SetLastError(MARK);
    report(" set", (DWORD)(wide ? SetEnvironmentVariableW(name, long_wide) : SetEnvironmentVariableA("SAKELONG", long_narrow)));
    SetLastError(MARK);
    got_a = GetEnvironmentVariableA("SAKELONG", (char *)0, 0);
    report(" a", got_a);
    SetLastError(MARK);
    got_w = GetEnvironmentVariableW(name, (WCHAR *)0, 0);
    report(" w", got_w);
    long_narrow[0] = '#';
    SetLastError(MARK);
    report(" full", GetEnvironmentVariableA("SAKELONG", long_narrow, LONGEST));
    put(" ");
    put_hex((unsigned char)long_narrow[0]);
    put("\r\n");
    SetEnvironmentVariableA("SAKELONG", (const char *)0);
}

static void longs(void) {
    static const DWORD LENGTHS[] = {32760, 32765, 32766, 32767, 32768, 39000};
    DWORD at;
    for (at = 0; at < sizeof LENGTHS / sizeof LENGTHS[0]; at++) {
        one_long("long.a.", LENGTHS[at], 0);
        one_long("long.w.", LENGTHS[at], 1);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("envset: start\r\n");
    names();
    longs();
    put("envset: end\r\n");
    ExitProcess(42);
}
