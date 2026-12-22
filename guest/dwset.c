/*
 * 書体の集まりのもとの書体の並び (IDWriteFontSet) と、同じ形の書体が幾つもある家族から書体を選ぶ順。
 *
 * - set.<集まり>.*: IDWriteFontCollection1::GetFontSet の全ての書体の、太さ・幅・傾きの方式の家族と書体の名前、太さ・幅・傾き。集まりは
 *   0 と 1 が更新を確かめる前、2 と 3 が後の、太さ・幅・傾きの方式と活字の家族の方式。
 * - pick.<集まり>.<家族> 太さ,幅,傾き: 同じ形の書体が幾つもある家族の GetMatchingFonts の書体の名前。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);
typedef HRESULT(WINAPI *VALUESFN)(void *self, DWORD index, DWORD property, BOOL *exists, void **values);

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
static void set(DWORD number, void *from) {
    static const DWORD PROPERTIES[] = {1, 3, 10, 11, 12};
    void *fonts = NULL;
    DWORD count, i, k;
    add_field("set.", number);
    add_field(" hr=", (DWORD)SLOT(from, 7, OUTFN)(from, &fonts));
    count = SLOT(fonts, 3, GETFN)(fonts);
    add_field(" count=", count);
    flush();
    for (i = 0; i < count; i++) {
        add_field("set.", number);
        add_field(".", i);
        for (k = 0; k < COUNT(PROPERTIES); k++) {
            void *values = NULL;
            BOOL exists = 0;
            SLOT(fonts, 9, VALUESFN)(fonts, i, PROPERTIES[k], &exists, &values);
            add(" ");
            if (values != NULL) {
                add_english(values);
                release(values);
            }
        }
        flush();
    }
    release(fonts);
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
    DWORD families = SLOT(from, 3, GETFN)(from), n, i, k;
    for (n = 0; n < families; n++) {
        void *family = NULL;
        SLOT(from, 4, ATFN)(from, n, &family);
        for (i = 0; doubled(family) && i < COUNT(SHAPES); i++) {
            void *list = NULL;
            DWORD count;
            add_field("pick.", number);
            add_field(".", n);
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
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwset");
    for (i = 0; i < 4; i++) {
        void *got = NULL;
        if (i == 2) {
            SLOT(factory, 3, COLLECTIONFN)(factory, &got, 1);
            release(got);
        }
        SLOT(factory, 51, MODELFN)(factory, 0, i % 2 == 0, &got);
        pick(i, got);
        set(i, got);
        release(got);
    }
    put("dwset: done\r\n");
    ExitProcess(42);
}
