/*
 * DirectWrite のシステムの書体の集まり (IDWriteFactory::GetSystemFontCollection) の全ての家族と書体。
 *
 * - family.N 地域="名前"...: 家族の順の名前。
 * - font.N.M w= st= sy= sim= sym= m=...: 家族の書体の太さ・幅・傾き・模倣・記号か・寸法 (設計の単位の 10 語)。
 * - face.N.M 地域="名前"...: 書体の名前。
 * - file.N.M type= index= glyphs= path=: 書体のファイル。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

static void add_pair(DWORD family, DWORD font) {
    add_number(family);
    add(".");
    add_number(font);
}

/* 利用者のフォントの道筋の、利用者の名前の部分を * にする。 */
static void hide_user(void) {
    static const WCHAR USERS[] = {'C', ':', '\\', 'U', 'S', 'E', 'R', 'S', '\\', 0};
    DWORD i = 0, k = 0;
    while (USERS[i] != 0) {
        WCHAR c = text[i];
        if (c >= 'a' && c <= 'z') {
            c = (WCHAR)(c - 'a' + 'A');
        }
        if (c != USERS[i]) {
            return;
        }
        i++;
    }
    while (text[i + k] != 0 && text[i + k] != '\\') {
        k++;
    }
    if (k == 0) {
        return;
    }
    text[i] = '*';
    do {
        i++;
        text[i] = text[i + k - 1];
    } while (text[i] != 0);
}

static void put_file(DWORD n, DWORD m, void *font) {
    void *face = NULL;
    void *file = NULL;
    void *loader = NULL;
    void *local = NULL;
    const void *key = NULL;
    DWORD one = 1, size = 0;
    HRESULT hr = SLOT(font, 13, OUTFN)(font, &face);
    add("file.");
    add_pair(n, m);
    if (hr != 0) {
        add(" hr=");
        add_hex((DWORD)hr, 8);
        flush();
        return;
    }
    add_field(" type=", SLOT(face, 3, GETFN)(face));
    add_field(" index=", SLOT(face, 5, GETFN)(face));
    add_field(" sim=", SLOT(face, 6, GETFN)(face));
    add_field(" glyphs=", SLOT(face, 9, GETFN)(face) & 0xFFFFu);
    text[0] = 0;
    if (SLOT(face, 4, FILESFN)(face, &one, &file) == 0) {
        SLOT(file, 3, KEYFN)(file, &key, &size);
        SLOT(file, 4, OUTFN)(file, &loader);
        if (SLOT(loader, 0, QIFN)(loader, &IID_LOCAL_LOADER, &local) == 0) {
            SLOT(local, 5, PATHFN)(local, key, size, text, COUNT(text));
            release(local);
        }
        release(loader);
        release(file);
    }
    hide_user();
    add(" path=");
    add_wide(text);
    release(face);
    flush();
}

void entry(void) {
    DWORD families, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfonts");
    families = SLOT(collection, 3, GETFN)(collection);
    line("families", families);
    for (n = 0; n < families; n++) {
        void *family = NULL;
        void *strings = NULL;
        DWORD fonts, m;
        SLOT(collection, 4, ATFN)(collection, n, &family);
        SLOT(family, 6, OUTFN)(family, &strings);
        add_field("family.", n);
        add_strings(strings);
        release(strings);
        flush();
        fonts = SLOT(family, 4, GETFN)(family);
        for (m = 0; m < fonts; m++) {
            void *font = NULL;
            unsigned short metrics[10];
            DWORD i;
            SLOT(family, 5, ATFN)(family, m, &font);
            add("font.");
            add_pair(n, m);
            add_field(" w=", SLOT(font, 4, GETFN)(font));
            add_field(" st=", SLOT(font, 5, GETFN)(font));
            add_field(" sy=", SLOT(font, 6, GETFN)(font));
            add_field(" sim=", SLOT(font, 10, GETFN)(font));
            add_field(" sym=", SLOT(font, 7, GETFN)(font));
            SLOT(font, 11, METRICSFN)(font, metrics);
            for (i = 0; i < COUNT(metrics); i++) {
                add(i == 0 ? " m=" : ",");
                add_hex(metrics[i], 4);
            }
            flush();
            SLOT(font, 8, OUTFN)(font, &strings);
            add("face.");
            add_pair(n, m);
            add_strings(strings);
            release(strings);
            flush();
            put_file(n, m, font);
            release(font);
        }
        release(family);
    }
    put("dwfonts: done\r\n");
    ExitProcess(42);
}
