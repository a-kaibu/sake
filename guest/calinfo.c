/*
 * 暦の情報の列挙の縦断シナリオ (kernel32 の EnumCalendarInfoA)。Delphi の SysUtils は起動で、地域の暦が
 * 和暦・台湾・韓国のとき元号の名前 (CAL_SERASTRING) と元号の始まりの年 (CAL_IYEAROFFSETRANGE) をこれで読む
 * (QLIE ほか Delphi の体験版)。
 *
 * 地域 (英語 (米国)・日本語 (日本)・既定の地域)、暦 (グレゴリオ暦 1・2、和暦 3、全ての暦 ENUM_ALL_CALENDARS)、
 * 種類 (0x01-0x3F と CAL_NOUSEROVERRIDE・CAL_USE_CP_ACP・CAL_RETURN_NUMBER の組) ごとに、呼び戻しに渡った
 * 文字列のバイト (16 進) を順に書き、関数の値と最後のエラーを書く。続けて、呼び戻しが 0 を返すと止まるか、
 * NULL の呼び戻し、無い暦と種類の答えを書く。
 */
#include "out.h"

typedef BOOL(WINAPI *CalendarProc)(char *text);
IMPORT BOOL WINAPI EnumCalendarInfoA(CalendarProc proc, DWORD locale, DWORD calendar, DWORD type);

#define MARK 1234u

static DWORD calls;
static DWORD stop_after;

static void put_bytes(const char *bytes) {
    static const char digits[] = "0123456789abcdef";
    int i;
    for (i = 0; bytes[i] != 0 && i < 200; i++) {
        char pair[3];
        pair[0] = digits[((unsigned char)bytes[i]) >> 4];
        pair[1] = digits[((unsigned char)bytes[i]) & 0xFu];
        pair[2] = 0;
        put(pair);
    }
}

static BOOL WINAPI collect(char *text) {
    calls++;
    put(" [");
    if (text == NULL) {
        put("null");
    } else {
        put_bytes(text);
    }
    put("]");
    return stop_after == 0 || calls < stop_after;
}

static void query(const char *name, CalendarProc proc, DWORD locale, DWORD calendar, DWORD type) {
    DWORD got, error;
    calls = 0;
    put(name);
    put(" locale=");
    put_hex(locale);
    put(" calendar=");
    put_hex(calendar);
    put(" type=");
    put_hex(type);
    put(":");
    SetLastError(MARK);
    got = (DWORD)EnumCalendarInfoA(proc, locale, calendar, type);
    error = GetLastError();
    put(" returned=");
    put_hex(got);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put(" calls=");
    put_hex(calls);
    put("\r\n");
}

static const DWORD locales[] = {0x0409u, 0x0411u, 0x0400u, 0x0800u};
static const DWORD calendars[] = {1u, 2u, 3u, 0xFFFFFFFFu};
static const DWORD flags[] = {0u, 0x80000000u, 0x40000000u, 0x20000000u};

void entry(void) {
    DWORD l, c, t, f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("calinfo: start\r\n");
    stop_after = 0;
    for (l = 0; l < sizeof(locales) / sizeof(locales[0]); l++) {
        for (c = 0; c < sizeof(calendars) / sizeof(calendars[0]); c++) {
            for (t = 1; t < 0x40u; t++) {
                query("enum", collect, locales[l], calendars[c], t);
            }
        }
    }
    for (f = 1; f < sizeof(flags) / sizeof(flags[0]); f++) {
        for (t = 1; t < 0x40u; t++) {
            query("flag", collect, 0x0411u, 3u, t | flags[f]);
        }
    }
    stop_after = 1;
    query("stop", collect, 0x0411u, 3u, 4u);
    query("stop", collect, 0x0411u, 0xFFFFFFFFu, 4u);
    stop_after = 2;
    query("stop", collect, 0x0411u, 3u, 3u);
    stop_after = 0;
    query("null", NULL, 0x0411u, 3u, 4u);
    query("bad", collect, 0x0411u, 0u, 4u);
    query("bad", collect, 0x0411u, 4u, 4u);
    query("bad", collect, 0x0411u, 24u, 4u);
    query("bad", collect, 0x0411u, 3u, 0u);
    query("bad", collect, 0x0411u, 3u, 0x1000u);
    query("bad", collect, 0x12345678u, 1u, 4u);
    query("bad", collect, 0u, 1u, 4u);
    put("calinfo: end\r\n");
    ExitProcess(42);
}
