/*
 * 書体の代わりを探す決まりで、結合する文字と、前後をつなぐ文字と、家族の中の書体が替わる文字の並びが、どこで分かれるか。
 *
 * - map: もとの家族、太さと傾きと、文字の並び。初めから、覆われた残りをまた渡すことを終わりまで続け、覆われた長さと書体を並べる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

#define ROOM 6
/* 文字の並び。0 で終わる。 */
static const WCHAR STRINGS[][ROOM + 1] = {
    {0x2150, 0x2151, 0x2197, 0x2150},
    {0x2197, 0x2150, 0x2197},
    {0x2197, 0x300, 0x2197},
    {0x2197, 0x300, 0x2150},
    {0x2197, 'a', 0x2197, 0x2197},
    {0x2150, 0x200D, 0x2197, 0x2150},
    {0x2197, 0x200D, 0x2150, 0x2197},
    {0x2150, 0xFE0F, 0x2197},
    {0x2197, 0xFE0F, 0x2150},
    {'a', 0x591, 'a', 'b'},
    {0x591, 'a', 0x591},
    {0x591, 0x5D0, 0x591, 'a'},
    {0x300, 'a', 0x300, 0x5D0, 0x300, 0x410},
    {0x300, 0x300, 'a'},
    {0x300, 0x5D0, 'a'},
    {0x591, 0x300, 0x5D0},
    {0x591, 0x300, 'a'},
    {0x300, 0x591, 0x5D0},
    {0x300, 0x591, 'a'},
    {0x64B, 0x300, 0x627},
    {0x64B, 0x300, 'a'},
    {0x300, 0x3042, 0x300},
    {0x300, 0x200D, 0x5D0},
    {0x200D, 0x300, 0x5D0},
    {0x200D, 0x591, 'a'},
    {'a', 0x200D, 0x5D0, 'a'},
    {'a', 0x200D, 0x3042},
    {'a', 0x200D, 0x5D0, 0x5D0},
    {'a', 0x200D, 0x300, 0x5D0},
    {'a', 0x34F, 0x5D0, 'a'},
    {'a', 0x34F, 0x300, 0x5D0},
    {'a', 0x200D, 0x200D, 0x5D0},
    {'a', 0x200C, 0x5D0},
    {'a', 0xFE0F, 0x5D0},
    {'a', 0x640, 0x5D0},
    {'a', 0x640, 0x627},
    {0x640, 'a'},
    {0x640, 0x627, 'a'},
    {0x200D, 'a', 0x5D0},
    {0x200D, 'a', 'a', 0x3042},
    {0x200D, 0x3042, 0x3042},
    {0x34F, 'a', 0x3042},
    {0xFE0F, 'a'},
    {0xFE0F, 0x300, 'a'},
    {0xFE0F, 0x200D, 'a'},
    {0x3042, 0x300, 0x3042, 0x591, 0x3042},
    {0x3042, 0x3099, 0x4E00, 0x3099, 0x3042},
    {0x3042, 0x200D, 0x3042},
    {0x3042, 0xFE0F, 0x200D, 0x3042},
    {0x4E00, 0xDB40, 0xDD00, 0x4E00},
    {0xDB40, 0xDD00, 0x4E00},
    {0x5D0, 0x300, 'a', 0x300},
    {0x5D0, 0x591, 0x300, 0x5D0},
    {0xE31, 0xE01, 0xE31, 'a', 0xE31},
    {0xE01, 0xE31, 0x300, 0xE01},
    {0xE01, 0x591, 0xE01},
    {0xD83D, 0xDE00, 0x200D, 0xD83D, 0xDE00},
    {0xD83D, 0xDE00, 0x200D, 0x2764, 0xFE0F},
    {0xD83D, 0xDC4D, 0xD83C, 0xDFFB, 'a'},
    {0xD83C, 0xDFFB, 'a'},
    {'1', 0xFE0F, 0x20E3, 'a'},
    {'1', 0x20E3, 'a'},
    {0x2764, 0xFE0F, 0x2764},
    {0xD83C, 0xDDEF, 0xD83C, 0xDDF5, 'a'},
    {'a', 0xD800, 0x300, 'a'},
    {'a', 0x0D, 0x0A, 'a'},
    {'a', 0x0A, 0x300, 'a'},
    {'a', 0x200B, 0x300, 'a'},
    {0x915, 0x94D, 0x200D, 0x937, 0x995},
    {0x915, 0x9BC, 0x995},
    {0x1100, 0x1161, 0x11A8, 0xAC00},
    {0x2758, 'a', 0x2758},
    {'a', 'b', ' ', 0x3042, 0x6F22, 'c'},
};
static void *fallback;

static void mapped(const WCHAR *string, void *from, const WCHAR *family, DWORD weight, DWORD style) {
    DWORD start = 0, k;
    source_text = string;
    for (source_length = 0; source_length < ROOM && string[source_length] != 0; source_length++) {
    }
    add("map \"");
    if (family != NULL) {
        add_wide(family);
    }
    add_field("\" ", weight);
    add_field(" ", style);
    for (k = 0; k < source_length; k++) {
        add(" ");
        add_hex(string[k], 4);
    }
    while (start < source_length) {
        DWORD covered = MARK, scale = MARK;
        void *font = NULL;
        HRESULT hr = SLOT(fallback, 3, MAPFN)(fallback, (void *)&source, start, source_length - start, from, family, weight, style, 5, &covered, &font, &scale);
        if (hr != 0 || scale != F_ONE || covered == 0) {
            add(" hr=");
            add_hex((DWORD)hr, 8);
            add(" scale=");
            add_hex(scale, 8);
            break;
        }
        add_field(" | ", covered);
        add(" ");
        add_font(font);
        if (font != NULL) {
            release(font);
        }
        start += covered;
    }
    flush();
}

void entry(void) {
    static const WCHAR LOCALE[] = {'e', 'n', '-', 'u', 's', 0};
    static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
    static const DWORD LOOKS[][2] = {{400, 0}, {600, 0}, {700, 1}};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfalljoin");
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    source_locale = LOCALE;
    for (i = 0; i < COUNT(LOOKS); i++) {
        for (k = 0; k < COUNT(STRINGS); k++) {
            mapped(STRINGS[k], NULL, NULL, LOOKS[i][0], LOOKS[i][1]);
            mapped(STRINGS[k], collection, GOTHIC, LOOKS[i][0], LOOKS[i][1]);
        }
    }
    put("dwfalljoin: done\r\n");
    ExitProcess(42);
}
