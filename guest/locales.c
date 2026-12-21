/*
 * 地域の列挙の縦断シナリオ (kernel32 の EnumSystemLocalesA と、列挙した地域の GetLocaleInfoA)。Visual C++ の C の
 * ランタイムの setlocale ("Japanese_Japan.932" など) は、EnumSystemLocalesA (LCID_INSTALLED) の呼び返しで地域ごとに
 * GetLocaleInfoA の英語の言語と国の名前・略称・コードページを読み、名前の合う地域を探す。
 *
 * LCID_INSTALLED と LCID_SUPPORTED の列挙について、呼び返しに来た文字列を来た順に書き、地域ごとに setlocale が
 * 読む種類 (LOCALE_ILANGUAGE・LOCALE_SABBREVLANGNAME・LOCALE_SABBREVCTRYNAME・LOCALE_IDEFAULTCODEPAGE・
 * LOCALE_IDEFAULTANSICODEPAGE・LOCALE_SENGLANGUAGE・LOCALE_SENGCOUNTRY) の A 版の値を書く (印字できない
 * バイトは \xHH)。列挙の戻り値と最後のエラーも書く。0 と不正な旗の列挙と、呼び返しが FALSE を返して止める列挙も書く。
 */
#include "out.h"

IMPORT int WINAPI GetLocaleInfoA(DWORD locale, DWORD type, char *data, int len);
IMPORT BOOL WINAPI EnumSystemLocalesA(BOOL(WINAPI *proc)(char *), DWORD flags);

#define MARK 1234u
#define LCID_INSTALLED 1u
#define LCID_SUPPORTED 2u

static const DWORD kinds[] = {0x0001u, 0x0003u, 0x0007u, 0x000Bu, 0x1004u, 0x1001u, 0x1002u};
static DWORD calls;
static BOOL details;
/* 0 でなければ、この回数目の呼び返しで FALSE を返す。 */
static DWORD stop_at;

static void put_text(const char *text, int len) {
    static const char digits[] = "0123456789abcdef";
    int i;
    for (i = 0; i < len; i++) {
        unsigned char byte = (unsigned char)text[i];
        char one[5];
        if (byte >= 0x20u && byte < 0x7Fu && byte != '\\') {
            one[0] = (char)byte;
            one[1] = 0;
        } else {
            one[0] = '\\';
            one[1] = 'x';
            one[2] = digits[byte >> 4];
            one[3] = digits[byte & 0xFu];
            one[4] = 0;
        }
        put(one);
    }
}

static DWORD parse_hex(const char *text) {
    DWORD value = 0;
    while (*text) {
        char c = *text++;
        value <<= 4;
        if (c >= '0' && c <= '9') {
            value |= (DWORD)(c - '0');
        } else if (c >= 'a' && c <= 'f') {
            value |= (DWORD)(c - 'a' + 10);
        } else if (c >= 'A' && c <= 'F') {
            value |= (DWORD)(c - 'A' + 10);
        }
    }
    return value;
}

static BOOL WINAPI each(char *text) {
    DWORD i, lcid;
    int len;
    calls++;
    put(" ");
    put(text);
    if (!details) {
        return calls != stop_at;
    }
    lcid = parse_hex(text);
    for (i = 0; i < sizeof(kinds) / sizeof(kinds[0]); i++) {
        char data[256];
        int got = GetLocaleInfoA(lcid, kinds[i], data, sizeof data);
        put(i == 0 ? " =" : "|");
        len = got > 0 ? got - 1 : 0;
        if (got == 0) {
            put("!");
            put_hex(GetLastError());
        } else {
            put_text(data, len);
        }
    }
    put("\r\n");
    return TRUE;
}

static void enumerate(const char *label, DWORD flags, BOOL with_details) {
    BOOL got;
    DWORD error;
    calls = 0;
    details = with_details;
    put("enum.");
    put(label);
    put(":");
    if (with_details) {
        put("\r\n");
    }
    SetLastError(MARK);
    got = EnumSystemLocalesA(each, flags);
    error = GetLastError();
    put(with_details ? "enum." : "\r\nenum.");
    put(label);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" calls=");
    put_hex(calls);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("locales: start\r\n");
    enumerate("installed", LCID_INSTALLED, TRUE);
    enumerate("supported", LCID_SUPPORTED, FALSE);
    enumerate("zero", 0, FALSE);
    enumerate("both", LCID_INSTALLED | LCID_SUPPORTED, FALSE);
    enumerate("alternate", 4u, FALSE);
    enumerate("bad", 8u, FALSE);
    stop_at = 3;
    enumerate("stop", LCID_INSTALLED, FALSE);
    stop_at = 1;
    enumerate("stop_alternate", 4u, FALSE);
    put("locales: end\r\n");
    ExitProcess(42);
}
