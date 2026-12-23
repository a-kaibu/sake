/*
 * DirectWrite の文字のレイアウトの、書体の設計の寸法から決まる行の高さと基線。
 *
 * - <家族>: 空の文字列のレイアウトの、大きさ 16 と 13.5 での行の高さと基線 (集まりの、機械のフォントの全ての家族)。
 * - mixed: 二つの家族が混じる行の高さと基線。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"
#include "dwpath.h"

typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);

static WCHAR family_name[64];
static BOOL family_own;
static BOOL named(DWORD index) {
    void *family = NULL, *names = NULL;
    HRESULT hr = SLOT(collection, 4, ATFN)(collection, index, &family);
    if (hr != 0) {
        return 0;
    }
    family_own = own_font(family);
    SLOT(family, 6, OUTFN)(family, &names);
    family_name[0] = 0;
    SLOT(names, 8, TEXTFN)(names, 0, family_name, COUNT(family_name));
    release(names);
    release(family);
    return 1;
}
static void add_line(void *layout) {
    DWORD count = 0;
    SLOT(layout, 59, ITEMSFN)(layout, items, COUNT(items), &count);
    add(" ");
    add_hex(items[0][3], 8);
    add("/");
    add_hex(items[0][4], 8);
}
static void *laid(const WCHAR *family, DWORD size, DWORD length) {
    static const WCHAR LINE[] = {'\n'};
    void *format = NULL, *layout = NULL;
    SLOT(factory, 15, FORMATFN)(factory, family, NULL, 400, 0, 5, size, ENGLISH, &format);
    SLOT(factory, 18, LAYOUTFN)(factory, LINE, length, format, 0x42c80000u, 0x42c80000u, &layout);
    release(format);
    return layout;
}

void entry(void) {
    static const DWORD SIZES[] = {0x41800000u, 0x41580000u};
    static const WCHAR SPACE[] = {'\n'};
    DWORD index, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwheight");
    for (index = 0; named(index); index++) {
        if (family_own) {
            continue;
        }
        add_wide(family_name);
        for (k = 0; k < COUNT(SIZES) * 2; k++) {
            void *layout = laid(family_name, SIZES[k / 2], k % 2);
            add_line(layout);
            release(layout);
        }
        {
            /* 改行の字だけ別の家族の行。 */
            void *layout = laid(GOTHIC, SIZES[0], COUNT(SPACE));
            SLOT(layout, 31, NAMEDFN)(layout, family_name, 0, 1);
            SLOT(layout, 41, NAMEDFN)(layout, ENGLISH, 0, 1);
            add(" mixed");
            add_line(layout);
            release(layout);
        }
        flush();
    }
    put("dwheight: done\r\n");
    ExitProcess(42);
}
