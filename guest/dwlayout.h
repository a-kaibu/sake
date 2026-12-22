/* DirectWrite の文字のレイアウト (IDWriteTextLayout) を調べるゲストの共通の部分。 */
#ifndef SAKE_GUEST_DWLAYOUT_H
#define SAKE_GUEST_DWLAYOUT_H

#include "dwfonts.h"

typedef HRESULT(WINAPI *FORMATFN)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef HRESULT(WINAPI *LAYOUTFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, void **got);
typedef HRESULT(WINAPI *GDILAYOUTFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD ppd, const void *transform, BOOL natural, void **got);
typedef HRESULT(WINAPI *ITEMSFN)(void *self, void *items, DWORD room, DWORD *count);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};

/* 寸法を書き出す文字列。空の文字列も含む。 */
typedef struct {
    const char *name;
    DWORD length;
    const WCHAR *units;
} Sample;
#define SAMPLE(name, units) {name, COUNT(units), units}

static const WCHAR S_ONE[] = {'A'};
static const WCHAR S_WORDS[] = {'h', 'e', 'l', 'l', 'o', ' ', 'w', 'o', 'r', 'l', 'd', ' ', 'f', 'o', 'o'};
static const WCHAR S_SPACES[] = {' ', ' ', 'a', ' ', ' ', ' ', 'b', ' ', ' '};
static const WCHAR S_LF[] = {'a', 'b', '\n', 'c'};
static const WCHAR S_CRLF[] = {'a', ' ', '\r', '\n', 'b', '\r', '\n'};
static const WCHAR S_ONLY[] = {'\n'};
static const WCHAR S_BREAKS[] = {'a', '\r', 'b', '\n', '\r', 'c', 0x0B, 'd', 0x0C, 'e', 0x85, 'f', 0x2028, 'g', 0x2029, 'h'};
static const WCHAR S_KANA[] = {0x3042, 0x3044, 0x3046, 0x3001, 0x3048, 0x304A, 0x3002, 0x304B, 0x304D};
static const WCHAR S_KINSOKU[] = {0x300C, 0x6F22, 0x5B57, 0x300D, 0x3001, 0x3063, 0x30FC, 0xFF08, 0x4E00, 0xFF09, 0xFF01};
static const WCHAR S_MIXED[] = {'A', 'B', 'C', 0x6F22, 0x5B57, 'd', 'e', 'f', ' ', 0x304B, 0x306A, '1', '2', '3'};
static const WCHAR S_TABS[] = {'a', '\t', 'b', 'c', '\t', '\t', 'd'};
static const WCHAR S_SOFT[] = {'a', 'b', 'c', 0xAD, 'd', 'e', 'f', 0xAD, 'g'};
static const WCHAR S_LONG[] = {'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r'};
static const WCHAR S_PAIR[] = {'a', 0xD842, 0xDF9F, 'b', 0x3000, 0x3042, 0xA0, 'c'};
static const WCHAR S_MARKS[] = {'(', 'a', ')', '-', 'b', '/', 'c', ',', ' ', '"', 'd', '"', '!', '?', '$', '1', '.', '5', '%'};
static const WCHAR S_COMBINED[] = {0x304B, 0x3099, 'e', 0x0301, 0x200B, 'x', 0x200D, 'y', 0xFF76, 0xFF9E};

static const Sample SAMPLES[] = {
    {"empty", 0, S_ONE},
    SAMPLE("one", S_ONE),
    SAMPLE("words", S_WORDS),
    SAMPLE("spaces", S_SPACES),
    SAMPLE("lf", S_LF),
    SAMPLE("crlf", S_CRLF),
    SAMPLE("only", S_ONLY),
    SAMPLE("breaks", S_BREAKS),
    SAMPLE("kana", S_KANA),
    SAMPLE("kinsoku", S_KINSOKU),
    SAMPLE("mixed", S_MIXED),
    SAMPLE("tabs", S_TABS),
    SAMPLE("soft", S_SOFT),
    SAMPLE("long", S_LONG),
    SAMPLE("pair", S_PAIR),
    SAMPLE("marks", S_MARKS),
    SAMPLE("combined", S_COMBINED),
};

/* 大きさ `size` の MS ゴシックの形式。 */
static inline void *gothic(DWORD size) {
    void *got = NULL;
    SLOT(factory, 15, FORMATFN)(factory, GOTHIC, NULL, 400, 0, 5, size, ENGLISH, &got);
    return got;
}

static DWORD items[64][6];

static inline void add_words(const DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        add(i == 0 ? "" : ",");
        add_hex(words[i], 8);
    }
}

/* 文字列全体の寸法と、行ごとの寸法。 */
static inline void metrics_and_lines(const char *name, void *layout) {
    DWORD metrics[9], count = MARK, i;
    HRESULT hr;
    for (i = 0; i < COUNT(metrics); i++) {
        metrics[i] = MARK;
    }
    hr = SLOT(layout, 60, OUTFN)(layout, metrics);
    add(name);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add(" ");
    add_words(metrics, COUNT(metrics));
    hr = SLOT(layout, 59, ITEMSFN)(layout, items, COUNT(items), &count);
    add(" lines hr=");
    add_hex((DWORD)hr, 8);
    add_field(" count=", count);
    for (i = 0; hr == 0 && i < count; i++) {
        add_field(" ", items[i][0]);
        add_field("/", items[i][1]);
        add_field("/", items[i][2]);
        add("/");
        add_hex(items[i][3], 8);
        add("/");
        add_hex(items[i][4], 8);
        add_field("/", items[i][5]);
    }
    flush();
}

/* まとまりごとの幅と、長さと印の語。 */
static inline void clusters(const char *name, void *layout) {
    static DWORD found[256][2];
    DWORD count = MARK, i;
    HRESULT hr = SLOT(layout, 62, ITEMSFN)(layout, found, COUNT(found), &count);
    add(name);
    add(" clusters hr=");
    add_hex((DWORD)hr, 8);
    add_field(" count=", count);
    for (i = 0; hr == 0 && i < count; i++) {
        add(" ");
        add_hex(found[i][0], 8);
        add("/");
        add_hex(found[i][1], 8);
    }
    flush();
}

#endif
