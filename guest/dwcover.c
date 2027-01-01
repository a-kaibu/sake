/*
 * 家族の書体が持つ文字: 機械に一部の書体だけを置く家族 (Segoe UI と Verdana) の、模倣していない書体ごとに、IDWriteFont::HasCharacter が
 * U+0000 から U+10FFFF で真を答える文字の範囲を出力する。機械に置く書体 (segoeui.ttf と verdana.ttf) はそのファイルの字の対応で答えるので出さない。
 *
 * - face: ファイルの名前と、ファイルの中の実体の番号。続く行がその書体の持つ文字の範囲 (初め-終わり)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef DWORD(WINAPI *COUNTFN)(void *self);
typedef HRESULT(WINAPI *MADEFN)(void *self, void **got);
typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);

#define END 0x110000u
#define PER_LINE 8u

static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};

static void file_of(void *font) {
    void *face = NULL, *file = NULL, *loader = NULL, *local = NULL;
    const void *key = NULL;
    DWORD size = 0, count = 1, i, last = 0;
    static WCHAR path[260];
    SLOT(font, 13, MADEFN)(font, &face);
    SLOT(face, 4, FILESFN)(face, &count, &file);
    SLOT(file, 3, KEYFN)(file, &key, &size);
    SLOT(file, 4, MADEFN)(file, &loader);
    SLOT(loader, 0, QUERYFN)(loader, &IID_LOCAL_LOADER, &local);
    path[0] = 0;
    SLOT(local, 5, PATHFN)(local, key, size, path, COUNT(path));
    for (i = 0; path[i] != 0; i++) {
        if (path[i] == '\\') {
            last = i + 1;
        }
    }
    add("face \"");
    add_wide(path + last);
    add_field("\" ", SLOT(face, 5, COUNTFN)(face));
    flush();
    release(local);
    release(loader);
    release(file);
    release(face);
}

static void characters(void *font) {
    DWORD point, first = 0, ranges = 0;
    BOOL before = FALSE;
    for (point = 0; point <= END; point++) {
        BOOL has = FALSE;
        if (point < END) {
            SLOT(font, 12, HASFN)(font, point, &has);
        }
        if (has && !before) {
            first = point;
        }
        if (!has && before) {
            add(" ");
            add_hex(first, 6);
            add("-");
            add_hex(point - 1, 6);
            if (++ranges % PER_LINE == 0) {
                flush();
            }
        }
        before = has;
    }
    if (ranges % PER_LINE != 0) {
        flush();
    }
}

/* 機械に置く書体の番号 (太さ 400・傾き無し)。 */
static BOOL placed(void *font) {
    return SLOT(font, 4, COUNTFN)(font) == 400 && SLOT(font, 6, COUNTFN)(font) == 0;
}

static void family_of(const WCHAR *name) {
    void *family = NULL;
    DWORD index = 0, count, i;
    BOOL exists = FALSE;
    SLOT(collection, 5, FINDFN)(collection, name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    count = SLOT(family, 4, COUNTFN)(family);
    for (i = 0; i < count; i++) {
        void *font = NULL;
        SLOT(family, 5, ATFN)(family, i, &font);
        if (SLOT(font, 10, COUNTFN)(font) == 0 && !placed(font)) {
            file_of(font);
            characters(font);
        }
        release(font);
    }
    release(family);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwcover");
    family_of(SEGOE);
    family_of(VERDANA);
    put("dwcover: done\r\n");
    ExitProcess(42);
}
