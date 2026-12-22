/*
 * 機械の書体の族の名前と寸法の列挙 (GdipNewInstalledFontCollection)、別名の指す族、共通の族、LOGFONT の名前と文字集合の選ぶ族。
 *
 * sake は、この出力 (1252 は CI の Windows の gdiplist.golden、932 は日本語版 Windows の gdiplist.932.txt) から機械の族の表を作る
 * (crates/sake/build/families.rs)。族の寸法の読み出しは、機械の書体の控えの有無で最後のエラーを変えるので、状態だけを書く。
 */
#include "gdiplus.h"
#include "gdi.h"
#include "gdipfam.h"

IMPORT DWORD WINAPI GdipGetGenericFontFamilySansSerif(GPOBJ *made);
IMPORT DWORD WINAPI GdipGetGenericFontFamilySerif(GPOBJ *made);
IMPORT DWORD WINAPI GdipGetGenericFontFamilyMonospace(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFontFromLogfontW(HDC dc, const void *logfont, GPOBJ *made);

#define MOST 2000
#define NAMED 41

static GPOBJ families[MOST];
static GPOBJ painter;
/* 英語の名前と違う名前の、族の番号と言語。 */
static DWORD localized[MOST][2];
static DWORD localized_count;

/* 名前を、0 の前まで四桁の 16 進で続けて書く。 */
static void say_units(const U16 *text) {
    static const char DIGITS[] = "0123456789abcdef";
    char four[5];
    say(" ");
    for (; *text != 0; text++) {
        four[0] = DIGITS[*text >> 12];
        four[1] = DIGITS[*text >> 8 & 15];
        four[2] = DIGITS[*text >> 4 & 15];
        four[3] = DIGITS[*text & 15];
        four[4] = 0;
        say(four);
    }
}

static void say_called(GPOBJ family, DWORD language) {
    U16 text[33];
    GdipGetFamilyName(family, text, language);
    say_units(text);
}

/* 英語と既定の言語と LOGFONT の名前と、四つの寸法と、LOGFONT の文字集合。 */
static void say_family(const char *name, GPOBJ family) {
    U16 cells[4] = {0, 0, 0, 0};
    DWORD log[23];
    GPOBJ font = NULL;
    DWORD i;
    GdipCreateFont(family, ONE, 0, 2, &font);
    GdipGetLogFontW(font, painter, log);
    GdipDeleteFont(font);
    GdipGetEmHeight(family, 0, cells);
    GdipGetCellAscent(family, 0, cells + 1);
    GdipGetCellDescent(family, 0, cells + 2);
    GdipGetLineSpacing(family, 0, cells + 3);
    say(name);
    say_called(family, 0x409);
    say_called(family, 0);
    say_units((const U16 *)(log + 7));
    for (i = 0; i < 4; i++) {
        say(" ");
        say_dec(cells[i]);
    }
    say(" ");
    say_dec(log[5] >> 24);
    end_line();
}

/* 族 `index` の、英語の名前と違う言語の名前。言語は 0x401 から 0x443 と、中国語の地域。 */
static void say_languages(int index) {
    static const DWORD REGIONS[4] = {0x804, 0xc04, 0x1004, 0x1404};
    U16 english[33];
    DWORD i;
    GdipGetFamilyName(families[index], english, 0x409);
    for (i = 0; i < 71; i++) {
        const DWORD language = i < 67 ? 0x401 + i : REGIONS[i - 67];
        U16 text[33];
        DWORD k;
        GdipGetFamilyName(families[index], text, language);
        for (k = 0; text[k] == english[k] && text[k] != 0; k++) {
        }
        if (text[k] != english[k]) {
            localized[localized_count][0] = (DWORD)index;
            localized[localized_count][1] = language;
            localized_count++;
            say("named ");
            say_dec((DWORD)index);
            say(" ");
            say_dec(language);
            say_units(text);
            end_line();
        }
    }
}

/* 別名と、族の無い名前。 */
static const U16 *const OTHER_NAMES[NAMED] = {
    u"Arial Baltic", u"Arial CE", u"Arial CYR", u"Arial Greek", u"Arial TUR", u"Courier", u"Courier New Baltic", u"Courier New CE",
    u"Courier New CYR", u"Courier New Greek", u"Courier New TUR", u"Fixedsys", u"Helv", u"Helvetica", u"MS Sans Serif", u"MS Serif",
    u"MS Shell Dlg", u"MS Shell Dlg 2", u"Small Fonts", u"System", u"Tahoma Armenian", u"Terminal", u"Times", u"Times New Roman Baltic",
    u"Times New Roman CE", u"Times New Roman CYR", u"Times New Roman Greek", u"Times New Roman TUR", u"Tms Rmn", u"No such face",
    u"\uff2d\uff33 \u30b7\u30b9\u30c6\u30e0", u"", u"Arabic Transparent", u"David Transparent", u"Miriam Transparent",
    u"Fixed Miriam Transparent", u"Rod Transparent", u"FangSong_GB2312", u"KaiTi_GB2312", u"Modern", u"Roman",
};

static void aliases(void) {
    DWORD i;
    for (i = 0; i < NAMED; i++) {
        GPOBJ family = NULL;
        DWORD status = GdipCreateFontFamilyFromName(OTHER_NAMES[i], NULL, &family);
        say("alias");
        say_units(OTHER_NAMES[i]);
        say(" ");
        say_dec(status);
        if (family != NULL) {
            say_called(family, 0x409);
        }
        end_line();
    }
}

/* 名前 `name` の LOGFONT からのフォント: 文字集合 0・1・128 の各々で、太さ 0・400・700 と、太さ 400 の斜体。書くのは、族の並びの番号 (作れなければ `-` と
 * 状態)、書式、大きさ。 */
static void say_faces(HDC dc, const U16 *name, int found) {
    static const DWORD CHARSETS[3] = {0, 0x01000000, 0x80000000};
    static const DWORD SHAPES[4][2] = {{0, 0}, {400, 0}, {700, 0}, {400, 1}};
    DWORD i;
    DWORD k;
    say("face");
    say_units(name);
    for (i = 0; i < 12; i++) {
        DWORD log[23];
        GPOBJ font = NULL;
        GPOBJ family = NULL;
        DWORD style = 0;
        REAL size = 0;
        DWORD status;
        int at;
        for (k = 0; k < 23; k++) {
            log[k] = 0;
        }
        log[0] = (DWORD)-20;
        log[4] = SHAPES[i % 4][0];
        log[5] = CHARSETS[i / 4] | SHAPES[i % 4][1];
        for (k = 0; name[k] != 0; k++) {
            ((U16 *)(log + 7))[k] = name[k];
        }
        status = GdipCreateFontFromLogfontW(dc, log, &font);
        if (status != 0) {
            say(" -");
            say_dec(status);
            continue;
        }
        GdipGetFamily(font, &family);
        GdipGetFontStyle(font, (int *)&style);
        GdipGetFontSize(font, &size);
        GdipDeleteFont(font);
        for (at = 0; at < found && families[at] != family; at++) {
        }
        say(" ");
        say_dec((DWORD)at);
        say(",");
        say_dec(style);
        say(",");
        say_hex(size);
    }
    end_line();
}

void entry(void) {
    GPOBJ installed = NULL;
    GPOBJ image;
    GPOBJ family = NULL;
    int count = 0;
    int found = 0;
    int i;
    HDC dc;
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    painter = new_canvas(&image);
    GdipGetGenericFontFamilySansSerif(&family);
    say_family("sans", family);
    GdipGetGenericFontFamilySerif(&family);
    say_family("serif", family);
    GdipGetGenericFontFamilyMonospace(&family);
    say_family("mono", family);
    aliases();
    GdipNewInstalledFontCollection(&installed);
    SetLastError(MARK);
    GdipGetFontCollectionFamilyCount(installed, &count);
    GdipGetFontCollectionFamilyList(installed, MOST, families, &found);
    say_value("count", 0, &count);
    say_value("found", 0, &found);
    for (i = 0; i < found; i++) {
        say_family("family", families[i]);
    }
    for (i = 0; i < found; i++) {
        say_languages(i);
    }
    gp_flush();
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < found; i++) {
        U16 name[33];
        GdipGetFamilyName(families[i], name, 0x409);
        say_faces(dc, name, found);
    }
    for (i = 0; i < NAMED; i++) {
        say_faces(dc, OTHER_NAMES[i], found);
    }
    for (i = 0; i < (int)localized_count; i++) {
        U16 name[33];
        GdipGetFamilyName(families[localized[i][0]], name, localized[i][1]);
        say_faces(dc, name, found);
    }
    DeleteDC(dc);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
