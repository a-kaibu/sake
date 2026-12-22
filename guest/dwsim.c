/*
 * 頼む太さと傾きのために模倣した書体の名前・寸法・情報の文字列と、作った face が一覧の書体のものと同じポインタか。
 *
 * - sim.*: 家族ごとの GetMatchingFonts の、模倣した書体の太さ・傾き・模倣と、書体の名前。
 * - bold.*: 全ての家族の、太く模倣した書体の太さ・幅・傾き・模倣と名前。
 * - info.*: MS Gothic の一覧にある模倣した書体の情報の文字列。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

static const WCHAR *const NAMES[] = {L"Arial", L"Bahnschrift", L"Calibri", L"Segoe UI", L"Yu Gothic", L"Malgun Gothic", L"MS Gothic", L"Webdings"};

static void *family_named(const WCHAR *name) {
    void *family = NULL;
    DWORD index = 0;
    BOOL exists = 0;
    SLOT(collection, 5, FINDFN)(collection, name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    return family;
}

static void simulated(DWORD number, void *font) {
    unsigned short words[10];
    void *strings = NULL;
    void *face = NULL;
    void *back = NULL;
    void *names = NULL;
    DWORD i;
    add_field("sim.", number);
    add_field(" ", SLOT(font, 4, GETFN)(font));
    add_field("/", SLOT(font, 5, GETFN)(font));
    add_field("/", SLOT(font, 6, GETFN)(font));
    add_field("/", SLOT(font, 10, GETFN)(font));
    add_field(" sym=", SLOT(font, 7, GETFN)(font));
    SLOT(font, 11, METRICSFN)(font, words);
    for (i = 0; i < 10; i++) {
        add(i == 0 ? " " : ",");
        add_hex(words[i], 4);
    }
    SLOT(font, 8, OUTFN)(font, &strings);
    add_strings(strings);
    release(strings);
    SLOT(font, 13, OUTFN)(font, &face);
    add_field(" face=", SLOT(face, 6, GETFN)(face));
    add(" back=");
    add_hex((DWORD)SLOT(collection, 6, FROMFACE)(collection, face, &back), 8);
    if (back != NULL) {
        add_field(" ", SLOT(back, 4, GETFN)(back));
        add_field("/", SLOT(back, 5, GETFN)(back));
        add_field("/", SLOT(back, 6, GETFN)(back));
        add_field("/", SLOT(back, 10, GETFN)(back));
        SLOT(back, 8, OUTFN)(back, &names);
        add_strings(names);
        release(names);
        release(back);
    }
    release(face);
    flush();
}

static void bolds(DWORD number, void *family) {
    DWORD i, k, count;
    for (k = 0; k < 3; k += 2) {
        void *list = NULL;
        SLOT(family, 8, MATCHFN)(family, 700, 5, k, &list);
        count = SLOT(list, 4, GETFN)(list);
        for (i = 0; i < count; i++) {
            void *font = NULL;
            void *strings = NULL;
            SLOT(list, 5, ATFN)(list, i, &font);
            if ((SLOT(font, 10, GETFN)(font) & 1u) != 0) {
                add_field("bold.", number);
                add_field(" ", SLOT(font, 4, GETFN)(font));
                add_field("/", SLOT(font, 5, GETFN)(font));
                add_field("/", SLOT(font, 6, GETFN)(font));
                add_field("/", SLOT(font, 10, GETFN)(font));
                SLOT(font, 8, OUTFN)(font, &strings);
                add_strings(strings);
                release(strings);
                flush();
            }
            release(font);
        }
        release(list);
    }
}

void entry(void) {
    DWORD n, i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwsim");
    for (n = 0; n < COUNT(NAMES); n++) {
        void *family = family_named(NAMES[n]);
        for (k = 0; k < 3; k += 2) {
            void *list = NULL;
            DWORD count;
            SLOT(family, 8, MATCHFN)(family, k == 0 ? 700 : 750, 5, k, &list);
            count = SLOT(list, 4, GETFN)(list);
            for (i = 0; i < count; i++) {
                void *font = NULL;
                SLOT(list, 5, ATFN)(list, i, &font);
                if (SLOT(font, 10, GETFN)(font) != 0) {
                    simulated(n, font);
                }
                release(font);
            }
            release(list);
        }
        release(family);
    }
    k = SLOT(collection, 3, GETFN)(collection);
    for (n = 0; n < k; n++) {
        void *family = NULL;
        SLOT(collection, 4, ATFN)(collection, n, &family);
        bolds(n, family);
        release(family);
    }
    {
        static const char *const ROWS[] = {"regular", "oblique", "bold", "bold oblique"};
        void *family = family_named(L"MS Gothic");
        for (i = 0; i < 4; i++) {
            void *font = NULL;
            SLOT(family, 5, ATFN)(family, i, &font);
            information(ROWS[i], font);
            release(font);
        }
        release(family);
    }
    put("dwsim: done\r\n");
    ExitProcess(42);
}
