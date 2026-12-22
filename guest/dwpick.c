/*
 * 同じ形の書体が幾つもある家族から書体を選ぶ順。集まりの、番号の順には出ない、もとの書体の並びで決まる。
 *
 * - pick.<集まり>.<家族> 太さ,幅,傾き: GetMatchingFonts の書体の名前。集まりは 0 と 1 が更新を確かめる前、2 と 3 が後の、太さ・幅・傾きの
 *   方式と活字の家族の方式。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwpath.h"

typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

/* 文字列の en-us (無ければ初め) の文字列。 */
static void add_english(void *strings) {
    static const WCHAR LOCALE[] = {'e', 'n', '-', 'u', 's', 0};
    DWORD index = 0;
    BOOL exists = 0;
    SLOT(strings, 4, FINDFN)(strings, LOCALE, &index, &exists);
    text[0] = 0;
    SLOT(strings, 8, TEXTFN)(strings, exists ? index : 0, text, COUNT(text));
    add("\"");
    add_wide(text);
    add("\"");
}
/* 同じ太さ・幅・傾きの、模倣していない書体が二つあるか。 */
static BOOL doubled(void *family) {
    DWORD count = SLOT(family, 4, GETFN)(family), i, last = 0;
    for (i = 0; i < count; i++) {
        void *font = NULL;
        DWORD shape;
        SLOT(family, 5, ATFN)(family, i, &font);
        shape = SLOT(font, 4, GETFN)(font) * 100 + SLOT(font, 5, GETFN)(font) * 10 + SLOT(font, 6, GETFN)(font);
        if (SLOT(font, 10, GETFN)(font) != 0) {
            shape = 0;
        }
        release(font);
        if (shape != 0 && shape == last) {
            return TRUE;
        }
        last = shape;
    }
    return FALSE;
}
static void pick(DWORD number, void *from) {
    static const DWORD SHAPES[][3] = {{400, 5, 0}, {700, 5, 0}, {400, 5, 2}, {900, 5, 1}, {900, 5, 2}, {950, 9, 1}, {1, 1, 2}};
    DWORD families = SLOT(from, 3, GETFN)(from), n, i, k, shown = 0;
    for (n = 0; n < families; n++) {
        void *family = NULL;
        SLOT(from, 4, ATFN)(from, n, &family);
        if (own_font(family)) {
            release(family);
            continue;
        }
        for (i = 0; doubled(family) && i < COUNT(SHAPES); i++) {
            void *list = NULL;
            DWORD count;
            add_field("pick.", number);
            add_field(".", shown);
            add_field(" ", SHAPES[i][0]);
            add_field(",", SHAPES[i][1]);
            add_field(",", SHAPES[i][2]);
            add(":");
            SLOT(family, 8, MATCHFN)(family, SHAPES[i][0], SHAPES[i][1], SHAPES[i][2], &list);
            count = SLOT(list, 4, GETFN)(list);
            for (k = 0; k < count; k++) {
                void *font = NULL, *names = NULL;
                SLOT(list, 5, ATFN)(list, k, &font);
                SLOT(font, 8, OUTFN)(font, &names);
                add(" ");
                add_english(names);
                release(names);
                release(font);
            }
            release(list);
            flush();
        }
        release(family);
        shown++;
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwpick");
    for (i = 0; i < 4; i++) {
        void *got = NULL;
        if (i == 2) {
            SLOT(factory, 3, COLLECTIONFN)(factory, &got, 1);
            release(got);
        }
        SLOT(factory, 51, MODELFN)(factory, 0, i % 2 == 0, &got);
        pick(i, got);
        release(got);
    }
    put("dwpick: done\r\n");
    ExitProcess(42);
}
