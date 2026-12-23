/* GDI+ の書体を測るゲストが共に使う宣言と書き出し。gdiplus.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPFAM_H
#define SAKE_GUEST_GDIPFAM_H

#include "gdipbmp.h"

typedef unsigned short U16;

IMPORT DWORD WINAPI GdipCreateFontFamilyFromName(const U16 *name, GPOBJ collection, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneFontFamily(GPOBJ family, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteFontFamily(GPOBJ family);
IMPORT DWORD WINAPI GdipGetFamilyName(GPOBJ family, U16 *name, DWORD language);
IMPORT DWORD WINAPI GdipGetEmHeight(GPOBJ family, int style, U16 *value);
IMPORT DWORD WINAPI GdipGetCellAscent(GPOBJ family, int style, U16 *value);
IMPORT DWORD WINAPI GdipGetCellDescent(GPOBJ family, int style, U16 *value);
IMPORT DWORD WINAPI GdipGetLineSpacing(GPOBJ family, int style, U16 *value);
IMPORT DWORD WINAPI GdipIsStyleAvailable(GPOBJ family, int style, BOOL *value);
IMPORT DWORD WINAPI GdipNewInstalledFontCollection(GPOBJ *made);
IMPORT DWORD WINAPI GdipNewPrivateFontCollection(GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePrivateFontCollection(GPOBJ *collection);
IMPORT DWORD WINAPI GdipPrivateAddMemoryFont(GPOBJ collection, const void *font, int size);
IMPORT DWORD WINAPI GdipPrivateAddFontFile(GPOBJ collection, const U16 *name);
IMPORT DWORD WINAPI GdipGetFontCollectionFamilyCount(GPOBJ collection, int *count);
IMPORT DWORD WINAPI GdipGetFontCollectionFamilyList(GPOBJ collection, int sought, GPOBJ *families, int *found);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneFont(GPOBJ font, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteFont(GPOBJ font);
IMPORT DWORD WINAPI GdipGetFamily(GPOBJ font, GPOBJ *family);
IMPORT DWORD WINAPI GdipGetFontStyle(GPOBJ font, int *style);
IMPORT DWORD WINAPI GdipGetFontSize(GPOBJ font, REAL *size);
IMPORT DWORD WINAPI GdipGetFontUnit(GPOBJ font, int *unit);
IMPORT DWORD WINAPI GdipGetFontHeight(GPOBJ font, GPOBJ graphics, REAL *height);
IMPORT DWORD WINAPI GdipGetFontHeightGivenDPI(GPOBJ font, REAL dpi, REAL *height);
IMPORT DWORD WINAPI GdipGetLogFontA(GPOBJ font, GPOBJ graphics, void *logfont);
IMPORT DWORD WINAPI GdipGetLogFontW(GPOBJ font, GPOBJ graphics, void *logfont);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ graphics, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ graphics, REAL scale);

/* 渡されたポインタの有無。引数の評価の順によらないように、書かれる変数は番地で受け取る。 */
static inline void say_made(const char *name, DWORD status, const GPOBJ *made) {
    say(name);
    say("=");
    say_status(status);
    say(*made == (GPOBJ)UNSET ? " unset" : (*made == NULL ? " null" : " made"));
    end_line();
}

/* 書き込まれた 32 ビットの値。 */
static inline void say_value(const char *name, DWORD status, const void *value) {
    say(name);
    say("=");
    say_status(status);
    say_words((const DWORD *)value, 1);
    end_line();
}

/* 言語 `language` の名前。書き込まれた所まで。 */
static inline void say_name(const char *name, GPOBJ family, DWORD language) {
    U16 text[40];
    DWORD i;
    for (i = 0; i < 40; i++) {
        text[i] = 0xcccc;
    }
    say(name);
    say(" ");
    say_hex(language);
    say("=");
    say_status(GdipGetFamilyName(family, text, language));
    for (i = 0; i < 40 && text[i] != 0xcccc; i++) {
        say(" ");
        say_hex(text[i]);
    }
    end_line();
}

/* 二つのポインタが同じか。 */
static inline void say_same(const char *name, GPOBJ one, GPOBJ other) {
    say(name);
    say(one == other ? "=same" : "=other");
    end_line();
}

/* 四つの寸法と、書式の有無。 */
static inline void say_cells(const char *name, GPOBJ family, int style) {
    U16 cells[4] = {0xcccc, 0xcccc, 0xcccc, 0xcccc};
    BOOL available = (BOOL)UNSET;
    DWORD i;
    say(name);
    say(" ");
    say_hex((DWORD)style);
    say("=");
    say_status(GdipGetEmHeight(family, style, cells));
    say(" ");
    say_status(GdipGetCellAscent(family, style, cells + 1));
    say(" ");
    say_status(GdipGetCellDescent(family, style, cells + 2));
    say(" ");
    say_status(GdipGetLineSpacing(family, style, cells + 3));
    say(" ");
    say_status(GdipIsStyleAvailable(family, style, &available));
    for (i = 0; i < 4; i++) {
        say(" ");
        say_dec(cells[i]);
    }
    say(" ");
    say_hex((DWORD)available);
    end_line();
}

/* フォントの持つ値と、四つの解像度での高さ。 */
static inline void say_font(const char *name, GPOBJ font, GPOBJ family) {
    static const REAL DPI[4] = {0x42c00000, 0x42900000, 0x43160000, 0xbf800000};
    DWORD style = UNSET;
    DWORD unit = UNSET;
    REAL size = UNSET;
    GPOBJ held = (GPOBJ)UNSET;
    DWORD i;
    say(name);
    say("=");
    say_status(GdipGetFontStyle(font, (int *)&style));
    say(" ");
    say_status(GdipGetFontSize(font, &size));
    say(" ");
    say_status(GdipGetFontUnit(font, (int *)&unit));
    say(" ");
    say_status(GdipGetFamily(font, &held));
    say_words(&style, 1);
    say_words(&size, 1);
    say_words(&unit, 1);
    say(held == family ? " same" : (held == (GPOBJ)UNSET ? " unset" : " other"));
    for (i = 0; i < 4; i++) {
        REAL height = UNSET;
        say(" ");
        say_status(GdipGetFontHeightGivenDPI(font, DPI[i], &height));
        say_words(&height, 1);
    }
    end_line();
}

/* 両方の LOGFONT の中身。 */
static inline void say_logfont(const char *name, GPOBJ font, GPOBJ graphics) {
    DWORD wide[23];
    DWORD narrow[15];
    DWORD i;
    for (i = 0; i < 23; i++) {
        wide[i] = UNSET;
    }
    for (i = 0; i < 15; i++) {
        narrow[i] = UNSET;
    }
    say(name);
    say(" w=");
    say_status(GdipGetLogFontW(font, graphics, wide));
    say_words(wide, 23);
    end_line();
    say(name);
    say(" a=");
    say_status(GdipGetLogFontA(font, graphics, narrow));
    say_words(narrow, 15);
    end_line();
}

/* 絵とその描く先。 */
static inline GPOBJ new_canvas(GPOBJ *image) {
    GPOBJ made = NULL;
    *image = new_bitmap(16, 16, ARGB);
    GdipGetImageGraphicsContext(*image, &made);
    return made;
}

#endif
