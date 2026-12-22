/*
 * IDWriteFontFamily::GetFirstMatchingFont と GetMatchingFonts の選び方。傾き・太さ・幅の書体の揃い方が違う家族で、頼む値の組ごとに、
 * 選ばれた書体の並び (太さ・幅・傾き・模倣・ファイルの名前) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

/* 書体 `font` のファイルの道筋を text に読む。 */
static void read_path(void *face) {
    void *file = NULL;
    void *loader = NULL;
    void *local = NULL;
    const void *key = NULL;
    DWORD one = 1, size = 0;
    text[0] = 0;
    if (SLOT(face, 4, FILESFN)(face, &one, &file) != 0) {
        return;
    }
    SLOT(file, 3, KEYFN)(file, &key, &size);
    SLOT(file, 4, OUTFN)(file, &loader);
    if (SLOT(loader, 0, QIFN)(loader, &IID_LOCAL_LOADER, &local) == 0) {
        SLOT(local, 5, PATHFN)(local, key, size, text, COUNT(text));
        release(local);
    }
    release(loader);
    release(file);
}

static const WCHAR *file_name(void) {
    const WCHAR *name = text;
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        if (text[i] == '\\') {
            name = &text[i + 1];
        }
    }
    return name;
}

static void add_font(void *font) {
    void *face = NULL;
    add_field(" ", SLOT(font, 4, GETFN)(font));
    add_field("/", SLOT(font, 5, GETFN)(font));
    add_field("/", SLOT(font, 6, GETFN)(font));
    add_field("/", SLOT(font, 10, GETFN)(font));
    if (SLOT(font, 13, OUTFN)(font, &face) == 0) {
        read_path(face);
        release(face);
        add("/");
        add_wide(file_name());
    }
}

static void match(DWORD number, void *family, DWORD weight, DWORD stretch, DWORD style) {
    void *first = NULL;
    void *list = NULL;
    DWORD count, i;
    add_field("m.", number);
    add_field(" ", weight);
    add_field(",", stretch);
    add_field(",", style);
    add(":");
    SLOT(family, 7, MATCHFN)(family, weight, stretch, style, &first);
    add_font(first);
    release(first);
    add(" |");
    SLOT(family, 8, MATCHFN)(family, weight, stretch, style, &list);
    count = SLOT(list, 4, GETFN)(list);
    for (i = 0; i < count; i++) {
        void *got = NULL;
        SLOT(list, 5, ATFN)(list, i, &got);
        add_font(got);
        release(got);
    }
    release(list);
    flush();
}

static void name_of(void *family) {
    void *strings = NULL;
    SLOT(family, 6, OUTFN)(family, &strings);
    add_strings(strings);
    release(strings);
}

void entry(void) {
    static const DWORD FAMILIES[] = {0, 1, 2, 12, 14, 16, 33, 47, 48, 53, 70, 73, 76};
    static const DWORD WEIGHTS[] = {1, 100, 200, 300, 325, 350, 375, 400, 450, 500, 550, 551, 600, 650, 700, 750, 800, 900, 950, 999};
    static const DWORD FEW[] = {1, 400, 600, 700, 900};
    static const DWORD STRETCHES[] = {1, 2, 3, 4, 6, 7, 9};
    DWORD n, i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwmatch");
    for (n = 0; n < COUNT(FAMILIES); n++) {
        void *family = NULL;
        SLOT(collection, 4, ATFN)(collection, FAMILIES[n], &family);
        add_field("family.", FAMILIES[n]);
        name_of(family);
        flush();
        for (k = 0; k < 3; k++) {
            for (i = 0; i < COUNT(WEIGHTS); i++) {
                match(FAMILIES[n], family, WEIGHTS[i], 5, k);
            }
        }
        for (k = 0; k < COUNT(STRETCHES); k++) {
            for (i = 0; i < COUNT(FEW); i++) {
                match(FAMILIES[n], family, FEW[i], STRETCHES[k], 0);
            }
        }
        release(family);
    }
    put("dwmatch: done\r\n");
    ExitProcess(42);
}
