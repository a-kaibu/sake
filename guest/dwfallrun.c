/*
 * DirectWrite の IDWriteFontFallback::MapCharacters の、覆う長さの止まる所と、文字列を渡す側の呼ばれ方。
 *
 * - weight / slant: 同じ組の文字の列で、選んだ書体に無い文字が混じるとき。
 * - mixed / pair: もとの家族に有る文字と代用対を、短く区切って渡すとき。
 * - short locale: 地域の答える長さが範囲より短いとき。
 * - late: 文字列の答えが途中から失敗するとき。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ABSENT[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', 0};
static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
/* 0x2197 は太さ 600 と 700 の Segoe UI に無く、0x591 と 0x200D は斜めの Segoe UI に無い。どれも隣の文字と同じ組。 */
static const WCHAR S_ARROW[] = {0x2150, 0x2151, 0x2197, 0x2150};
static const WCHAR S_ARROW_FIRST[] = {0x2197, 0x2150, 0x2197};
static const WCHAR S_ACCENT[] = {'a', 0x591, 'a', 'b'};
static const WCHAR S_ACCENT_FIRST[] = {0x591, 'a', 0x591};
static const WCHAR S_SPACES[] = {0x2000, 0x200D, 0x2001};
static const WCHAR S_MIXED[] = {0x0180, 'a', 0x0180, 0x0181, 'a', 'b', 0x0180};
static const WCHAR S_LACKED[] = {0x0180, 0x0181, 0x0180, 'a', 'b', 0x0180};
static const WCHAR S_PAIRS[] = {0xD83D, 0xDE00, 0xD83D, 0xDE01, 'a', 0xD83D};
static const WCHAR S_THAI[] = {'a', 0x0E01, 0x0E02, 0x0E03, 'b'};

static void *fallback;
static void mapped(const WCHAR *string, DWORD total, DWORD start, DWORD length, const WCHAR *family, DWORD weight, DWORD style) {
    DWORD covered = MARK, scale = MARK;
    void *font = (void *)MARK;
    HRESULT hr;
    source_text = string;
    source_length = total;
    hr = SLOT(fallback, 3, MAPFN)(fallback, (void *)&source, start, length, collection, family, weight, style, 5, &covered, &font, &scale);
    add("map \"");
    add_wide(family);
    add_field("\" ", total);
    add_field(" ", start);
    add_field("+", length);
    add_field(" weight=", weight);
    add_field(" style=", style);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" covered=", covered);
    add(" scale=");
    add_hex(scale, 8);
    add(" ");
    if (hr == 0) {
        add_font(font);
        if (font != NULL) {
            release(font);
        }
    } else {
        add_field("out=", (DWORD)font);
    }
    flush();
}
#define MAPPED(string, start, family, weight, style) mapped(string, COUNT(string), start, COUNT(string) - (start), family, weight, style)

static void strings(DWORD weight, DWORD style) {
    MAPPED(S_ARROW, 0, ABSENT, weight, style);
    MAPPED(S_ARROW, 2, ABSENT, weight, style);
    MAPPED(S_ARROW_FIRST, 0, ABSENT, weight, style);
    MAPPED(S_ACCENT, 0, ABSENT, weight, style);
    MAPPED(S_ACCENT, 1, ABSENT, weight, style);
    MAPPED(S_ACCENT_FIRST, 0, ABSENT, weight, style);
    MAPPED(S_SPACES, 0, ABSENT, weight, style);
    MAPPED(S_SPACES, 1, ABSENT, weight, style);
}
static void walked(void) {
    MAPPED(S_ARROW, 0, ABSENT, 600, 0);
    MAPPED(S_MIXED, 0, GOTHIC, 400, 0);
    MAPPED(S_MIXED, 1, GOTHIC, 400, 0);
    MAPPED(S_MIXED, 2, GOTHIC, 400, 0);
    MAPPED(S_LACKED, 0, GOTHIC, 400, 0);
    MAPPED(S_LACKED, 1, GOTHIC, 400, 0);
    MAPPED(S_PAIRS, 0, GOTHIC, 400, 0);
    MAPPED(S_PAIRS, 1, GOTHIC, 400, 0);
    MAPPED(S_PAIRS, 0, ABSENT, 400, 0);
    MAPPED(S_PAIRS, 2, ABSENT, 400, 0);
    mapped(S_PAIRS, COUNT(S_PAIRS), 0, 1, GOTHIC, 400, 0);
    mapped(S_PAIRS, COUNT(S_PAIRS), 0, 3, GOTHIC, 400, 0);
    mapped(S_PAIRS, COUNT(S_PAIRS), 0, 3, ABSENT, 400, 0);
    mapped(S_THAI, COUNT(S_THAI), 1, 2, GOTHIC, 400, 0);
    mapped(S_THAI, COUNT(S_THAI), 1, 1, ABSENT, 400, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfallrun");
    source_locale = ENGLISH;
    result("fallback", SLOT(factory, 26, OUTFN)(factory, &fallback));
    line("weight", 400);
    strings(400, 0);
    line("weight", 600);
    strings(600, 0);
    line("slant", 2);
    strings(400, 2);
    source_shown = 1;
    source_whole_iid = 1;
    for (source_chunk = 0; source_chunk < 5; source_chunk++) {
        line("chunk", source_chunk);
        walked();
    }
    for (source_chunk = 0; source_chunk < 2; source_chunk++) {
        for (locale_most = 1; locale_most < 3; locale_most++) {
            line("short locale", locale_most);
            MAPPED(S_THAI, 1, GOTHIC, 400, 0);
            MAPPED(S_THAI, 1, ABSENT, 400, 0);
        }
        locale_most = 0xFFFFFFFFu;
    }
    source_chunk = 1;
    source_failing = (HRESULT)0x80004005u;
    for (source_fails_from = 1; source_fails_from < 5; source_fails_from++) {
        line("late", source_fails_from);
        MAPPED(S_THAI, 0, GOTHIC, 400, 0);
        MAPPED(S_THAI, 1, GOTHIC, 400, 0);
        MAPPED(S_THAI, 1, ABSENT, 400, 0);
    }
    line(" release", release(fallback));
    put("dwfallrun: done\r\n");
    ExitProcess(42);
}
