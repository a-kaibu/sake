/*
 * IDWriteFontFamily::GetFirstMatchingFont の答えが、GetMatchingFonts の並びの先頭と違うところ。
 *
 * - m.N 太さ,幅,傾き: 書き方は dwmatch.c と同じ。違う組だけを書く。
 * - different: 方式ごとの、調べた組の数と、違った組の数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwmatch.h"

typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

/* 二つの書体の、太さ・幅・傾き・模倣・ファイルが同じか。 */
static BOOL alike(void *a, void *b) {
    static const DWORD SLOTS[] = {4, 5, 6, 10};
    WCHAR name[64];
    void *face = NULL;
    const WCHAR *file;
    DWORD i;
    for (i = 0; i < COUNT(SLOTS); i++) {
        if (SLOT(a, SLOTS[i], GETFN)(a) != SLOT(b, SLOTS[i], GETFN)(b)) {
            return 0;
        }
    }
    SLOT(a, 13, OUTFN)(a, &face);
    read_path(face);
    release(face);
    file = file_name();
    for (i = 0; i < COUNT(name) - 1 && file[i] != 0; i++) {
        name[i] = file[i];
    }
    name[i] = 0;
    SLOT(b, 13, OUTFN)(b, &face);
    read_path(face);
    release(face);
    file = file_name();
    for (i = 0; name[i] == file[i]; i++) {
        if (name[i] == 0) {
            return 1;
        }
    }
    return 0;
}
static BOOL differs(void *family, DWORD weight, DWORD stretch, DWORD style) {
    void *first = NULL, *list = NULL, *head = NULL;
    BOOL same;
    SLOT(family, 7, MATCHFN)(family, weight, stretch, style, &first);
    SLOT(family, 8, MATCHFN)(family, weight, stretch, style, &list);
    SLOT(list, 5, ATFN)(list, 0, &head);
    same = alike(first, head);
    release(head);
    release(list);
    release(first);
    return !same;
}

void entry(void) {
    static const DWORD WEIGHTS[] = {350, 600, 750, 801, 900};
    static const DWORD STRETCHES[] = {3, 5};
    DWORD model;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfirstpick");
    for (model = 0; model < 2; model++) {
        void *from = NULL;
        DWORD families, n, shown = 0, asked = 0, different = 0;
        SLOT(factory, 51, MODELFN)(factory, 0, model, &from);
        families = SLOT(from, 3, GETFN)(from);
        for (n = 0; n < families; n++) {
            void *family = NULL;
            DWORD i;
            SLOT(from, 4, ATFN)(from, n, &family);
            if (own_font(family)) {
                release(family);
                continue;
            }
            for (i = 0; SLOT(family, 4, GETFN)(family) > 5 && i < COUNT(WEIGHTS) * COUNT(STRETCHES) * 2; i++) {
                DWORD weight = WEIGHTS[i / 4], stretch = STRETCHES[i / 2 % 2], style = i % 2 * 2;
                asked++;
                if (differs(family, weight, stretch, style)) {
                    different++;
                    match(shown, family, weight, stretch, style);
                }
            }
            release(family);
            shown++;
        }
        add_field("different.", model);
        add_field(" asked=", asked);
        add_field(" different=", different);
        flush();
        release(from);
    }
    put("dwfirstpick: done\r\n");
    ExitProcess(42);
}
