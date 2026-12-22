/*
 * IDWriteFontFamily::GetMatchingFonts が、頼まれた太さのために書体を太く模倣する境と、範囲の外の値の扱い。太さ 500 の書体を持つ Yu Gothic と、
 * 太さと傾きの揃った Segoe UI と、幅の揃った Bahnschrift で、頼む値の組ごとに、選ばれた書体の並び (太さ・幅・傾き・模倣) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

static void add_font(void *font) {
    add_field(" ", SLOT(font, 4, GETFN)(font));
    add_field("/", SLOT(font, 5, GETFN)(font));
    add_field("/", SLOT(font, 6, GETFN)(font));
    add_field("/", SLOT(font, 10, GETFN)(font));
}

static void match(void *family, DWORD weight, DWORD stretch, DWORD style) {
    void *first = NULL;
    void *list = NULL;
    DWORD result, count, i;
    add_number(weight);
    add_field(",", stretch);
    add_field(",", style);
    add(":");
    result = (DWORD)SLOT(family, 7, MATCHFN)(family, weight, stretch, style, &first);
    if (result != 0) {
        add(" 0x");
        add_hex(result, 8);
    }
    if (first != NULL) {
        add_font(first);
        release(first);
    }
    add(" |");
    result = (DWORD)SLOT(family, 8, MATCHFN)(family, weight, stretch, style, &list);
    if (result != 0) {
        add(" 0x");
        add_hex(result, 8);
    }
    count = list == NULL ? 0 : SLOT(list, 4, GETFN)(list);
    for (i = 0; i < count; i++) {
        void *got = NULL;
        SLOT(list, 5, ATFN)(list, i, &got);
        add_font(got);
        release(got);
    }
    if (list != NULL) {
        release(list);
    }
    flush();
}

static void *family_named(const WCHAR *name) {
    void *family = NULL;
    DWORD index = 0;
    BOOL exists = 0;
    SLOT(collection, 5, FINDFN)(collection, name, &index, &exists);
    line("exists", (DWORD)exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    return family;
}

void entry(void) {
    static const DWORD WEIGHTS[] = {0, 1000, 1500, 10000, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x102BC, 0x7FFFFFFF, 0x80000000, 0x800002BC, 0xFFFFFFFF};
    static const DWORD STRETCHES[] = {0, 10, 100, 0x7FFF, 0x8000, 0xFFFF, 0x10003, 0x7FFFFFFF, 0x80000003, 0xFFFFFFFF};
    static const DWORD STYLES[] = {3, 100, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x10001, 0x10002, 0x7FFFFFFF, 0x80000002, 0xFFFFFFFF};
    void *family;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwbold");
    family = family_named(L"Yu Gothic");
    for (i = 600; i <= 652; i++) {
        match(family, i, 5, 0);
    }
    release(family);
    family = family_named(L"Segoe UI");
    for (i = 0; i < COUNT(WEIGHTS); i++) {
        match(family, WEIGHTS[i], 5, 0);
    }
    for (i = 0; i < COUNT(STYLES); i++) {
        match(family, 400, 5, STYLES[i]);
        match(family, 700, 5, STYLES[i]);
    }
    release(family);
    family = family_named(L"Bahnschrift");
    for (i = 0; i < COUNT(STRETCHES); i++) {
        match(family, 400, STRETCHES[i], 0);
    }
    release(family);
    put("dwbold: done\r\n");
    ExitProcess(42);
}
