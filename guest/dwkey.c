/*
 * DirectWrite の書体のファイル (IDWriteFontFile) の種類と、道筋の読み手 (IDWriteLocalFontFileLoader) の鍵の読み方。
 *
 * - file.N 名前 key= size= analyze=: 家族の順に、ファイルの一つずつ。鍵の印と、IDWriteFontFile::Analyze の答え。配布物 (WINDOWSAPPS) の
 *   中のファイルの道筋は、版で変わる数字の並びを # にして書く。
 * - made.名前: 手で作った鍵の、道筋の長さ・道筋・時刻の答え。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwpath.h"

typedef HRESULT(WINAPI *ANALYZEFN)(void *self, BOOL *supported, DWORD *file, DWORD *face, DWORD *faces);
typedef HRESULT(WINAPI *TIMEFN)(void *self, const void *key, DWORD size, DWORD *time);
typedef HRESULT(WINAPI *PATHLENGTHFN)(void *self, const void *key, DWORD size, DWORD *length);

/* 書いたファイルの道筋。 */
static WCHAR paths[256][160];
static DWORD known;
static void *loader;

static BOOL same_text(const WCHAR *a, const WCHAR *b) {
    DWORD i;
    for (i = 0; a[i] == b[i]; i++) {
        if (a[i] == 0) {
            return 1;
        }
    }
    return 0;
}
/* 道筋 `path` を覚える。覚えていたら 0。 */
static BOOL new_path(const WCHAR *path) {
    DWORD i;
    for (i = 0; i < known; i++) {
        if (same_text(paths[i], path)) {
            return 0;
        }
    }
    if (known < COUNT(paths)) {
        for (i = 0; i < COUNT(paths[0]) - 1 && path[i] != 0; i++) {
            paths[known][i] = path[i];
        }
        paths[known][i] = 0;
        known++;
    }
    return 1;
}
/* 数字の並びを # 一つにした道筋。 */
static void add_masked(const WCHAR *path) {
    DWORD i;
    for (i = 0; path[i] != 0; i++) {
        BOOL digit = path[i] >= '0' && path[i] <= '9';
        if (!digit) {
            const WCHAR one[2] = {path[i], 0};
            add_wide(one);
        } else if (i == 0 || path[i - 1] < '0' || path[i - 1] > '9') {
            add_char('#');
        }
    }
}
static BOOL packaged(const WCHAR *path) {
    static const char WINDOWS[] = "C:\\WINDOWS\\FONTS\\";
    DWORD i;
    for (i = 0; WINDOWS[i] != 0; i++) {
        if (path[i] != (WCHAR)WINDOWS[i]) {
            return 1;
        }
    }
    return 0;
}

static void one_file(void *font) {
    void *face = NULL;
    void *file = NULL;
    void *plain = NULL;
    const unsigned char *key = NULL;
    DWORD one = 1, size = 0, type = MARK, face_type = MARK, faces = MARK;
    BOOL supported = 9;
    HRESULT hr;
    if (SLOT(font, 13, OUTFN)(font, &face) != 0) {
        return;
    }
    SLOT(face, 4, FILESFN)(face, &one, &file);
    SLOT(file, 3, KEYFN)(file, (const void **)&key, &size);
    SLOT(file, 4, OUTFN)(file, &plain);
    if (loader == NULL) {
        SLOT(plain, 0, QIFN)(plain, &IID_LOCAL_LOADER, &loader);
    }
    release(plain);
    text[0] = 0;
    SLOT(loader, 5, PATHFN)(loader, key, size, text, COUNT(text));
    if (new_path(text)) {
        BOOL other = packaged(text);
        add_field("file.", known - 1);
        add(" ");
        if (other) {
            add_masked(text);
        } else {
            add_wide(&text[17]);
        }
        add(" key=");
        add_hex(size > 9 ? key[8] | (DWORD)key[9] << 8 : 0, 4);
        if (other) {
            WCHAR rest[160];
            DWORD i;
            for (i = 0; i < COUNT(rest) - 1 && 10 + 2 * i + 1 < size; i++) {
                rest[i] = (WCHAR)(key[10 + 2 * i] | key[11 + 2 * i] << 8);
            }
            rest[i] = 0;
            add(" rest=");
            add_masked(rest);
            add_field(" ended=", rest[i - 1] == 0);
        } else {
            add_field(" size=", size);
        }
        hr = SLOT(file, 5, ANALYZEFN)(file, &supported, &type, &face_type, &faces);
        add(" analyze=");
        add_hex((DWORD)hr, 8);
        add_field(",", (DWORD)supported);
        add_field(",", type);
        add_field(",", face_type);
        add_field(",", faces);
        flush();
    }
    release(file);
    release(face);
}

/* 時刻 8 バイトの後に `units` の `bytes` バイトを置いた鍵。 */
static void forged(const char *name, const WCHAR *units, DWORD bytes) {
    static unsigned char key[128];
    DWORD i, length = MARK, time[2] = {MARK, MARK};
    HRESULT hr;
    for (i = 0; i < 8; i++) {
        key[i] = (unsigned char)(i + 1);
    }
    for (i = 0; i < bytes; i++) {
        key[8 + i] = ((const unsigned char *)units)[i];
    }
    hr = SLOT(loader, 4, PATHLENGTHFN)(loader, key, 8 + bytes, &length);
    add("made.");
    add(name);
    add(" length=");
    add_hex((DWORD)hr, 8);
    add_field(",", length);
    text[0] = 'z';
    text[1] = 'z';
    text[2] = 0;
    hr = SLOT(loader, 5, PATHFN)(loader, key, 8 + bytes, text, 100);
    add(" path=");
    add_hex((DWORD)hr, 8);
    add(",");
    add_wide(text);
    hr = SLOT(loader, 6, TIMEFN)(loader, key, 8 + bytes, time);
    add(" time=");
    add_hex((DWORD)hr, 8);
    add(",");
    add_hex(time[1], 8);
    add_hex(time[0], 8);
    flush();
}

void entry(void) {
    static const WCHAR STAR[] = {'*', 'X', '.', 'T', 'T', 'F', 0, 'Y', 0};
    static const WCHAR DRIVE[] = {'D', ':', '\\', 'a', '.', 'T', 'T', 'F', 0};
    static const WCHAR ODD[] = {'?', 'X', 0};
    static const WCHAR LOWER[] = {'*', 'a', '.', 't', 't', 'f', 0};
    static const WCHAR INNER[] = {'*', 'X', 0, 'Y', 'Z'};
    static const WCHAR ONLY[] = {'*', 0};
    static const WCHAR NONE[] = {0, 0};
    DWORD families, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwkey");
    families = SLOT(collection, 3, GETFN)(collection);
    for (i = 0; i < families; i++) {
        void *family = NULL;
        DWORD fonts, k;
        SLOT(collection, 4, ATFN)(collection, i, &family);
        fonts = own_font(family) ? 0 : SLOT(family, 4, GETFN)(family);
        for (k = 0; k < fonts; k++) {
            void *font = NULL;
            SLOT(family, 5, ATFN)(family, k, &font);
            one_file(font);
            release(font);
        }
        release(family);
    }
    forged("star", STAR, 14);
    forged("star cut", STAR, 12);
    forged("star odd", STAR, 13);
    forged("star two", STAR, 18);
    forged("star after", STAR, 16);
    forged("star odd after", STAR, 15);
    forged("inner", INNER, 8);
    forged("inner odd", INNER, 9);
    forged("inner cut", INNER, 6);
    forged("star empty", ONLY, 4);
    forged("star one", STAR, 2);
    forged("star none", &STAR[0], 0);
    forged("star half", STAR, 1);
    forged("star lower", LOWER, 14);
    forged("drive", DRIVE, 18);
    forged("drive cut", DRIVE, 16);
    forged("drive odd", DRIVE, 17);
    forged("other mark", ODD, 6);
    forged("empty", NONE, 2);
    forged("empty two", NONE, 4);
    put("dwkey: done\r\n");
    ExitProcess(42);
}
