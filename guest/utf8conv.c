/*
 * コードページ 65001 (UTF-8) の WideCharToMultiByte・MultiByteToWideChar の縦断シナリオ (kernel32)。古い体験版は
 * 文字列を 932 で読んだ後、UTF-8 に直す大きさを WideCharToMultiByte(CP_UTF8, 0, s, -1, NULL, 0, NULL, NULL) で尋ねる。
 *
 * - w.<名前>: UTF-16 の列を UTF-8 にする。size は大きさだけを尋ねた答え、out は 16 バイトの入れ物への答えと書いた
 *   バイト (0xCC で埋めてから)、strict は WC_ERR_INVALID_CHARS (0x80) の答え。各々の後の最後のエラー (前に 1234)。
 * - wflag.<旗>: "a" を旗 <旗> で変えた答えと最後のエラー。
 * - wflag2.<旗>: 一つだけの上位の代用 (D800 x) を旗 <旗> で変えた答え・最後のエラー・書いたバイト。
 * - wdef.*: lpDefaultChar・lpUsedDefaultChar を渡した答えと最後のエラー (used の値は前に 7)。
 * - wshort.<n>: "aあ😀" を n バイトの入れ物へ変えた答え・最後のエラー・入れ物の中身。
 * - m.<名前>: UTF-8 のバイトの列を UTF-16 にする。size・out (16 単位、0xCCCC で埋めてから)・strict
 *   (MB_ERR_INVALID_CHARS 0x8)。
 * - mflag.<旗>: "a" を旗 <旗> で変えた答えと最後のエラー。
 * - mflag2.<旗>: "é" と不正な C0 と x を旗 <旗> で変えた答え・最後のエラー・書いた単位。
 * - mshort.<n>: "aあ😀" を n 単位の入れ物へ変えた答え・最後のエラー・入れ物の中身。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI MultiByteToWideChar(DWORD cp, DWORD flags, const char *text, int len, WCHAR *wide, int wide_len);
IMPORT int WINAPI WideCharToMultiByte(DWORD cp, DWORD flags, const WCHAR *wide, int wide_len, char *text, int len,
                                      const char *default_char, BOOL *used_default);

#define MARK 1234u
#define UTF8 65001u

static void head(const char *group, const char *name, const char *part) {
    put(group);
    put(".");
    put(name);
    put(".");
    put(part);
    put("=");
}

static void answer(int result) {
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
}

static void bytes(const unsigned char *data, int n) {
    int i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(data[i]);
    }
}

static void units(const WCHAR *data, int n) {
    int i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(data[i]);
    }
}

static void wide_case(const char *name, const WCHAR *text, int len) {
    unsigned char buffer[16];
    int i, result;
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, text, len, NULL, 0, NULL, NULL);
    head("w", name, "size");
    answer(result);
    put("\r\n");
    for (i = 0; i < 16; i++) {
        buffer[i] = 0xCC;
    }
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, text, len, (char *)buffer, 16, NULL, NULL);
    head("w", name, "out");
    answer(result);
    bytes(buffer, result > 0 ? result : 0);
    put("\r\n");
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0x80, text, len, (char *)buffer, 16, NULL, NULL);
    head("w", name, "strict");
    answer(result);
    put("\r\n");
}

static void multi_case(const char *name, const char *text, int len) {
    WCHAR buffer[16];
    int i, result;
    SetLastError(MARK);
    result = MultiByteToWideChar(UTF8, 0, text, len, NULL, 0);
    head("m", name, "size");
    answer(result);
    put("\r\n");
    for (i = 0; i < 16; i++) {
        buffer[i] = 0xCCCC;
    }
    SetLastError(MARK);
    result = MultiByteToWideChar(UTF8, 0, text, len, buffer, 16);
    head("m", name, "out");
    answer(result);
    units(buffer, result > 0 ? result : 0);
    put("\r\n");
    SetLastError(MARK);
    result = MultiByteToWideChar(UTF8, 8, text, len, buffer, 16);
    head("m", name, "strict");
    answer(result);
    put("\r\n");
}

static const WCHAR w_ascii[] = {'A', 'b', 0};
static const WCHAR w_latin[] = {0xE9, 0};
static const WCHAR w_kana[] = {0x3042, 0x30A2, 0};
static const WCHAR w_euro[] = {0x20AC, 0};
static const WCHAR w_pair[] = {0xD83D, 0xDE00, 0};
static const WCHAR w_high[] = {0xD800, 'x', 0};
static const WCHAR w_low[] = {0xDC00, 'x', 0};
static const WCHAR w_high_end[] = {'x', 0xD800};
static const WCHAR w_swapped[] = {0xDE00, 0xD83D, 0};
static const WCHAR w_ffff[] = {0xFFFF, 0xFFFE, 0xFEFF, 0};
static const WCHAR w_nul[] = {'a', 0, 'b'};
static const WCHAR w_mixed[] = {'a', 0x3042, 0xD83D, 0xDE00};

static const DWORD wide_flags[] = {0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x480, 0x800, 0x1000};
static const DWORD multi_flags[] = {0x1, 0x2, 0x4, 0x8, 0x9, 0x10, 0x20, 0x40, 0x80, 0x100};

void entry(void) {
    unsigned char buffer[16];
    WCHAR wbuffer[16];
    BOOL used;
    char hex[11];
    int i, n, result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("utf8conv: start\r\n");

    wide_case("ascii", w_ascii, -1);
    wide_case("ascii_len", w_ascii, 2);
    wide_case("latin", w_latin, -1);
    wide_case("kana", w_kana, -1);
    wide_case("euro", w_euro, -1);
    wide_case("pair", w_pair, -1);
    wide_case("high", w_high, -1);
    wide_case("low", w_low, -1);
    wide_case("high_end", w_high_end, 2);
    wide_case("swapped", w_swapped, -1);
    wide_case("ffff", w_ffff, -1);
    wide_case("nul", w_nul, 3);
    wide_case("pair_half", w_pair, 1);

    for (i = 0; i < (int)(sizeof wide_flags / sizeof wide_flags[0]); i++) {
        SetLastError(MARK);
        result = WideCharToMultiByte(UTF8, wide_flags[i], w_ascii, -1, (char *)buffer, 16, NULL, NULL);
        put("wflag.");
        put_hex(wide_flags[i]);
        put("=");
        answer(result);
        put("\r\n");
    }

    for (i = 0; i < (int)(sizeof wide_flags / sizeof wide_flags[0]); i++) {
        int k;
        for (k = 0; k < 16; k++) {
            buffer[k] = 0xCC;
        }
        SetLastError(MARK);
        result = WideCharToMultiByte(UTF8, wide_flags[i], w_high, -1, (char *)buffer, 16, NULL, NULL);
        put("wflag2.");
        put_hex(wide_flags[i]);
        put("=");
        answer(result);
        bytes(buffer, result > 0 ? result : 0);
        put("\r\n");
    }
    used = 7;
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, w_high, -1, (char *)buffer, 16, "?", &used);
    put("wdef.high=");
    answer(result);
    put(" used=");
    put_hex((DWORD)used);
    bytes(buffer, result > 0 ? result : 0);
    put("\r\n");
    used = 7;
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0x80, w_high, -1, (char *)buffer, 16, NULL, &used);
    put("wdef.high_strict=");
    answer(result);
    put(" used=");
    put_hex((DWORD)used);
    put("\r\n");
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, w_ascii, -1, (char *)buffer, 16, "?", NULL);
    put("wdef.default=");
    answer(result);
    put("\r\n");
    used = 7;
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, w_ascii, -1, (char *)buffer, 16, NULL, &used);
    put("wdef.used=");
    answer(result);
    put(" used=");
    put_hex((DWORD)used);
    put("\r\n");
    used = 7;
    SetLastError(MARK);
    result = WideCharToMultiByte(UTF8, 0, w_ascii, -1, NULL, 0, NULL, &used);
    put("wdef.used_size=");
    answer(result);
    put(" used=");
    put_hex((DWORD)used);
    put("\r\n");

    for (n = 1; n <= 8; n++) {
        for (i = 0; i < 16; i++) {
            buffer[i] = 0xCC;
        }
        SetLastError(MARK);
        result = WideCharToMultiByte(UTF8, 0, w_mixed, 4, (char *)buffer, n, NULL, NULL);
        put("wshort.");
        hex[0] = (char)('0' + n);
        hex[1] = 0;
        put(hex);
        put("=");
        answer(result);
        bytes(buffer, 8);
        put("\r\n");
    }

    multi_case("ascii", "Ab", -1);
    multi_case("ascii_len", "Ab", 2);
    multi_case("latin", "\xC3\xA9", -1);
    multi_case("kana", "\xE3\x81\x82\xE3\x82\xA2", -1);
    multi_case("four", "\xF0\x9F\x98\x80", -1);
    multi_case("bom", "\xEF\xBB\xBF" "a", -1);
    multi_case("over_c0", "\xC0\x80x", -1);
    multi_case("over_c1", "\xC1\xBFx", -1);
    multi_case("over_e0", "\xE0\x80\x80x", -1);
    multi_case("over_f0", "\xF0\x80\x80\x80x", -1);
    multi_case("surrogate", "\xED\xA0\x80x", -1);
    multi_case("beyond", "\xF4\x90\x80\x80x", -1);
    multi_case("f5", "\xF5\x80\x80\x80x", -1);
    multi_case("ff", "\xFE\xFFx", -1);
    multi_case("cont", "\x80\xBFx", -1);
    multi_case("cut3", "\xE3\x81x", -1);
    multi_case("cut3_end", "x\xE3\x81", 3);
    multi_case("cut4_end", "x\xF0\x9F\x98", 4);
    multi_case("lead_lead", "\xE3\xE3\x81\x82", -1);
    multi_case("max", "\xF4\x8F\xBF\xBF", -1);
    multi_case("efbfbf", "\xEF\xBF\xBF\xEF\xBF\xBE", -1);
    multi_case("nul", "a\0b", 3);
    multi_case("cut4_mid3", "\xF0\x9F\x98x", -1);
    multi_case("cut4_mid2", "\xF0\x9Fx", -1);
    multi_case("e0_cut", "\xE0\xA0x", -1);
    multi_case("d7ff", "\xED\x9F\xBF\xEE\x80\x80", -1);
    multi_case("f0_ok", "\xF0\x90\x80\x80", -1);

    for (i = 0; i < 4; i++) {
        static const DWORD composite_flags[] = {0x1, 0x2, 0x4, 0x9};
        int k;
        for (k = 0; k < 16; k++) {
            wbuffer[k] = 0xCCCC;
        }
        SetLastError(MARK);
        result = MultiByteToWideChar(UTF8, composite_flags[i], "\xC3\xA9\xC0x", -1, wbuffer, 16);
        put("mflag2.");
        put_hex(composite_flags[i]);
        put("=");
        answer(result);
        units(wbuffer, result > 0 ? result : 0);
        put("\r\n");
    }

    for (i = 0; i < (int)(sizeof multi_flags / sizeof multi_flags[0]); i++) {
        SetLastError(MARK);
        result = MultiByteToWideChar(UTF8, multi_flags[i], "a", -1, wbuffer, 16);
        put("mflag.");
        put_hex(multi_flags[i]);
        put("=");
        answer(result);
        put("\r\n");
    }

    for (n = 1; n <= 5; n++) {
        for (i = 0; i < 16; i++) {
            wbuffer[i] = 0xCCCC;
        }
        SetLastError(MARK);
        result = MultiByteToWideChar(UTF8, 0, "a\xE3\x81\x82\xF0\x9F\x98\x80", 8, wbuffer, n);
        put("mshort.");
        hex[0] = (char)('0' + n);
        hex[1] = 0;
        put(hex);
        put("=");
        answer(result);
        units(wbuffer, 5);
        put("\r\n");
    }

    put("utf8conv: exit\r\n");
    ExitProcess(42);
}
