/*
 * DirectWrite の、書体に無い文字の代わりの書体 (IDWriteFontFallback::MapCharacters) と、色の字の分け方 (TranslateColorGlyphRun) の決まり。
 *
 * - fallback: 工場の渡すオブジェクトが同じかと、参照の数と、答えるインターフェイス。
 * - map: もとの家族と文字列と範囲ごとの、答え・覆った長さ・書体・倍率と、文字列を渡す側の呼ばれ方。
 * - color: 色の無い書体の字の並び。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

typedef HRESULT(WINAPI *COLORFN)(void *self, DWORD x, DWORD y, const void *run, const void *about, DWORD measuring, const DWORD *transform, DWORD palette, void **layers);
typedef HRESULT(WINAPI *COLOR4FN)(void *self, DWORD x, DWORD y, const void *run, const void *about, DWORD formats, DWORD measuring, const DWORD *transform, DWORD palette, void **layers);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ABSENT[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', 0};
static const WCHAR EMPTY[] = {0};
static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
static const WCHAR S_PLAIN[] = {'a', 'b', ' ', 0x3042, 0x6F22, 'c'};
static const WCHAR S_THAI[] = {'a', 0x0E01, 0x0E02, 'b'};
static const WCHAR S_EMOJI[] = {'a', 0xD83D, 0xDE00, 0x3042, 0xD83D};
static const WCHAR S_CONTROL[] = {'\n', 'a', '\t', 0x200B, 0xAD, 0x0E01, '\n', ' '};
/* 同じ組の中で、もとの家族に無い文字と有る文字が混じる。 */
static const WCHAR S_MIXED[] = {0x0180, 'a', 0x0180, 0x0181, 'a', 'b', 0x0180};
static const WCHAR S_PRIVATE[] = {0xE000, 'a', 0xE001, 0xFFFF};

static void *fallback;
static DWORD wanted_style = 0, wanted_stretch = 5;
static void mapped(const WCHAR *string, DWORD total, DWORD start, DWORD length, void *from, const WCHAR *family, DWORD weight) {
    DWORD covered = MARK, scale = MARK;
    void *font = (void *)MARK;
    HRESULT hr;
    source_text = string;
    source_length = total;
    SetLastError(MARK);
    hr = SLOT(fallback, 3, MAPFN)(fallback, (void *)&source, start, length, from, family, weight, wanted_style, wanted_stretch, &covered, &font, &scale);
    add("map \"");
    if (family != NULL) {
        add_wide(family);
    }
    add_field("\" ", total);
    add_field(" ", start);
    add_field("+", length);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", GetLastError());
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
static void walked(const WCHAR *string, DWORD total, const WCHAR *family) {
    DWORD i;
    for (i = 0; i < total; i++) {
        mapped(string, total, i, total - i, collection, family, 400);
    }
}
static void null_source(void) {
    DWORD covered = MARK, scale = MARK;
    void *font = (void *)MARK;
    result("null source", SLOT(fallback, 3, MAPFN)(fallback, NULL, 0, 1, NULL, NULL, 400, 0, 5, &covered, &font, &scale));
    line(" covered", covered);
    line(" font", (DWORD)font);
    line(" scale", scale);
}
/* 文字列を短く区切って渡すときと、渡す側が失敗を答えるとき。 */
static void failing_text(void) {
    source_failing = (HRESULT)0x80004005u;
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, 400);
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, ABSENT, 400);
}
static void failing_locale(void) {
    locale_failing = (HRESULT)0x80004005u;
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, 400);
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, ABSENT, 400);
}
static void chunks(void) {
    source_shown = 1;
    for (source_chunk = 1; source_chunk < 4; source_chunk++) {
        line("chunk", source_chunk);
        mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, 400);
        mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, ABSENT, 400);
        mapped(S_THAI, COUNT(S_THAI), 1, 3, collection, GOTHIC, 400);
        mapped(S_EMOJI, COUNT(S_EMOJI), 1, 4, collection, ABSENT, 400);
    }
    source_chunk = 0;
    guarded("failing text", failing_text);
    source_failing = 0;
    guarded("failing locale", failing_locale);
    locale_failing = 0;
    source_shown = 0;
}
static void past_end(void) { mapped(S_PLAIN, COUNT(S_PLAIN), 6, 1, collection, GOTHIC, 400); }
static void over_end(void) { mapped(S_PLAIN, COUNT(S_PLAIN), 5, 9, collection, GOTHIC, 400); }
static void null_locale(void) {
    source_locale = NULL;
    mapped(S_THAI, COUNT(S_THAI), 1, 2, collection, GOTHIC, 400);
}
static void wrong_locale(void) {
    static const WCHAR WRONG[] = {'!', '!', 0};
    DWORD i;
    source_locale = WRONG;
    for (i = 0; i < 64; i++) {
        mapped(S_THAI, COUNT(S_THAI), 1, 2, collection, GOTHIC, 400);
        mapped(S_CONTROL, COUNT(S_CONTROL), 0, 1, NULL, NULL, 400);
    }
}
static void maps(void) {
    static const WCHAR *const FAMILIES[] = {GOTHIC, ABSENT, EMPTY, NULL};
    DWORD i;
    source_shown = 1;
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, COUNT(S_PLAIN), collection, GOTHIC, 400);
    mapped(S_THAI, COUNT(S_THAI), 1, 3, collection, GOTHIC, 400);
    source_shown = 0;
    for (i = 0; i < COUNT(FAMILIES); i++) {
        walked(S_PLAIN, COUNT(S_PLAIN), FAMILIES[i]);
        walked(S_THAI, COUNT(S_THAI), FAMILIES[i]);
        walked(S_EMOJI, COUNT(S_EMOJI), FAMILIES[i]);
        walked(S_CONTROL, COUNT(S_CONTROL), FAMILIES[i]);
        walked(S_PRIVATE, COUNT(S_PRIVATE), FAMILIES[i]);
        walked(S_MIXED, COUNT(S_MIXED), FAMILIES[i]);
    }
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 2, NULL, GOTHIC, 700);
    mapped(S_THAI, COUNT(S_THAI), 1, 2, NULL, GOTHIC, 700);
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 0, NULL, GOTHIC, 400);
    guarded("past end", past_end);
    guarded("over end", over_end);
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, 0);
    mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, 1000);
    guarded("null source", null_source);
    guarded("null locale", null_locale);
    guarded("wrong locale", wrong_locale);
}
/* 太さ・幅・傾きを変えて、もとの家族と代わりの家族のどの書体になるか。0x2758 は太さ 400 の Segoe UI に無い。 */
static void shapes(void) {
    static const WCHAR S_BAR[] = {0x2758, 'a', 0x2758};
    static const DWORD SHAPES[][3] = {{400, 2, 5}, {700, 1, 5}, {300, 0, 5}, {550, 0, 3}, {900, 2, 9}, {1, 0, 1}, {999, 0, 5}, {350, 0, 5}, {600, 0, 5}, {400, 3, 5}, {400, 0, 10}, {400, 0, 0}};
    DWORD i;
    for (i = 0; i < COUNT(SHAPES); i++) {
        wanted_style = SHAPES[i][1];
        wanted_stretch = SHAPES[i][2];
        add_field("shape ", SHAPES[i][0]);
        add_field(",", wanted_style);
        add_field(",", wanted_stretch);
        flush();
        mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, GOTHIC, SHAPES[i][0]);
        mapped(S_PLAIN, COUNT(S_PLAIN), 0, 6, collection, ABSENT, SHAPES[i][0]);
        mapped(S_PLAIN, COUNT(S_PLAIN), 3, 3, collection, ABSENT, SHAPES[i][0]);
        mapped(S_THAI, COUNT(S_THAI), 1, 3, collection, ABSENT, SHAPES[i][0]);
        mapped(S_BAR, COUNT(S_BAR), 0, 3, collection, ABSENT, SHAPES[i][0]);
    }
    wanted_style = 0;
    wanted_stretch = 5;
}
static void colors(void) {
    static const unsigned short GLYPHS[] = {36, 2102};
    static const DWORD ADVANCES[] = {0x41000000u, 0x41800000u};
    void *family = NULL, *font = NULL, *face = NULL;
    DWORD run[8], index = 0, i;
    BOOL exists = 0;
    SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 5, ATFN)(family, 0, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    run[0] = (DWORD)face;
    run[1] = 0x41800000u;
    run[2] = COUNT(GLYPHS);
    run[3] = (DWORD)GLYPHS;
    run[4] = (DWORD)ADVANCES;
    run[5] = 0;
    run[6] = 0;
    run[7] = 0;
    for (i = 0; i < 12; i++) {
        void *layers = (void *)MARK;
        HRESULT hr;
        run[2] = i % 3 == 1 ? 0 : COUNT(GLYPHS);
        SetLastError(MARK);
        if (i < 6) {
            hr = SLOT(factory, 28, COLORFN)(factory, 0, 0, run, NULL, i % 2, NULL, i / 3 * 7, &layers);
        } else {
            hr = SLOT(factory, 40, COLOR4FN)(factory, 0, 0, run, NULL, i % 2 == 0 ? 0xFFu : 1u << (i - 6), 0, NULL, 0, &layers);
        }
        add_field("color ", i);
        add(" hr=");
        add_hex((DWORD)hr, 8);
        add_field(" error=", GetLastError());
        add_field(" out=", kind_of(layers));
        flush();
        if (hr == 0) {
            release(layers);
        }
    }
    release(face);
    release(font);
    release(family);
}

void entry(void) {
    void *again = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfall");
    source_locale = ENGLISH;
    line("factory before", add_ref(factory));
    release(factory);
    result("fallback", SLOT(factory, 26, OUTFN)(factory, &fallback));
    result("again", SLOT(factory, 26, OUTFN)(factory, &again));
    line(" same", again == fallback);
    line(" factory", add_ref(factory));
    release(factory);
    line(" release", release(again));
    maps();
    source_locale = JAPANESE;
    walked(S_PLAIN, COUNT(S_PLAIN), ABSENT);
    walked(S_THAI, COUNT(S_THAI), ABSENT);
    chunks();
    shapes();
    colors();
    line(" release", release(fallback));
    put("dwfall: done\r\n");
    ExitProcess(42);
}
