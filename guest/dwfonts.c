/*
 * DirectWrite のシステムの書体の集まり (IDWriteFactory::GetSystemFontCollection) の全ての家族と書体。
 *
 * - family.N 地域="名前"...: 家族の順の名前。
 * - font.N.M w= st= sy= sim= sym= m=...: 家族の書体の太さ・幅・傾き・模倣・記号か・寸法 (設計の単位の 10 語)。
 * - face.N.M 地域="名前"...: 書体の名前。
 * - file.N.M type= index= glyphs= path=: 書体のファイル。配布物 (WINDOWSAPPS) の中のファイルは、版で変わる置き場所を除いた名前。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

static void add_pair(DWORD family, DWORD font) {
    add_number(family);
    add(".");
    add_number(font);
}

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

/* 家族の初めの書体が、機械のフォント (C:\WINDOWS\FONTS) でなく利用者が自分で入れたフォントか。利用者のフォントは機械の
 * 一部でないので、数えず、書かない。 */
static BOOL own_font(void *family) {
    static const WCHAR USERS[] = {'C', ':', '\\', 'U', 'S', 'E', 'R', 'S', '\\', 0};
    void *font = NULL;
    void *face = NULL;
    DWORD i;
    SLOT(family, 5, ATFN)(family, 0, &font);
    if (SLOT(font, 13, OUTFN)(font, &face) != 0) {
        release(font);
        return 0;
    }
    read_path(face);
    release(face);
    release(font);
    for (i = 0; USERS[i] != 0; i++) {
        WCHAR c = text[i];
        if (c >= 'a' && c <= 'z') {
            c = (WCHAR)(c - 'a' + 'A');
        }
        if (c != USERS[i]) {
            return 0;
        }
    }
    return 1;
}

/* 道筋が Windows Terminal のような配布物 (WINDOWSAPPS) の中か。置き場所の名前に配布物の版が入り、機械の更新ごとに変わる。 */
static BOOL in_package(void) {
    static const char APPS[] = "\\WINDOWSAPPS\\";
    DWORD i, k;
    for (i = 0; text[i] != 0; i++) {
        for (k = 0; APPS[k] != 0 && text[i + k] == (WCHAR)APPS[k]; k++) {
        }
        if (APPS[k] == 0) {
            return 1;
        }
    }
    return 0;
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

static void put_file(DWORD n, DWORD m, void *font) {
    void *face = NULL;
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
    read_path(face);
    add(" path=");
    add_wide(in_package() ? file_name() : text);
    release(face);
    flush();
}

void entry(void) {
    DWORD families, i, n = 0, shown = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfonts");
    families = SLOT(collection, 3, GETFN)(collection);
    for (i = 0; i < families; i++) {
        void *family = NULL;
        SLOT(collection, 4, ATFN)(collection, i, &family);
        shown += own_font(family) ? 0u : 1u;
        release(family);
    }
    line("families", shown);
    for (i = 0; i < families; i++) {
        void *family = NULL;
        void *strings = NULL;
        DWORD fonts, m;
        SLOT(collection, 4, ATFN)(collection, i, &family);
        if (own_font(family)) {
            release(family);
            continue;
        }
        SLOT(family, 6, OUTFN)(family, &strings);
        add_field("family.", n);
        add_strings(strings);
        release(strings);
        flush();
        fonts = SLOT(family, 4, GETFN)(family);
        for (m = 0; m < fonts; m++) {
            void *font = NULL;
            unsigned short metrics[10];
            DWORD k;
            SLOT(family, 5, ATFN)(family, m, &font);
            add("font.");
            add_pair(n, m);
            add_field(" w=", SLOT(font, 4, GETFN)(font));
            add_field(" st=", SLOT(font, 5, GETFN)(font));
            add_field(" sy=", SLOT(font, 6, GETFN)(font));
            add_field(" sim=", SLOT(font, 10, GETFN)(font));
            add_field(" sym=", SLOT(font, 7, GETFN)(font));
            SLOT(font, 11, METRICSFN)(font, metrics);
            for (k = 0; k < COUNT(metrics); k++) {
                add(k == 0 ? " m=" : ",");
                add_hex(metrics[k], 4);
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
        n++;
    }
    put("dwfonts: done\r\n");
    ExitProcess(42);
}
