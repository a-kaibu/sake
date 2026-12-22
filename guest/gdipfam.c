/*
 * GDI+ の書体の集まり (GpFontCollection) と族 (GpFontFamily) の関数の格子。
 *
 * 渡す書体は全てこのゲストが持つ (kzfont.h の写し)。NULL の答え、名前の比べ方、言語ごとの名前、並びの順、借りの数、
 * OS/2 と hhea の値から決まる寸法を書く。
 */
#include "gdiplus.h"
#include "kzfont.h"
#include "gdipfam.h"

/* kzfont.h の書体の、書き換える表の位置。 */
#define AT_OS2 172
#define AT_HEAD 1144
#define AT_HHEA 1200
#define AT_NAMES 1392

static void put_be(unsigned char *at, DWORD value) {
    at[0] = (unsigned char)(value >> 8);
    at[1] = (unsigned char)value;
}

static DWORD get_be(const unsigned char *at) {
    return ((DWORD)at[0] << 24) | ((DWORD)at[1] << 16) | ((DWORD)at[2] << 8) | at[3];
}

/* `from` から `length` バイトの、四バイトずつの和。表は四バイトの境まで 0 で埋まっている。 */
static DWORD sum_be(const unsigned char *from, DWORD length) {
    DWORD sum = 0;
    DWORD i;
    for (i = 0; i < length; i += 4) {
        sum += get_be(from + i);
    }
    return sum;
}

static void put_be32(unsigned char *at, DWORD value) {
    put_be(at, value >> 16);
    put_be(at + 2, value);
}

/* 書き換えた書体の、表ごとの和と全体の和を付け直す。 */
static void seal_face(unsigned char *face) {
    DWORD i;
    put_be32(face + AT_HEAD + 8, 0);
    for (i = 0; i < face[5]; i++) {
        unsigned char *entry = face + 12 + 16 * i;
        put_be32(entry + 4, sum_be(face + get_be(entry + 8), get_be(entry + 12)));
    }
    put_be32(face + AT_HEAD + 8, 0xb1b0afbau - sum_be(face, sizeof FONT_OS2));
}

/* 名前の番号の下の三桁を `number` にした書体の写しを `to` に作る。GDI+ は渡した番地を後で読み直すので、写しごとに場所を分ける。 */
static void copy_face(unsigned char *to, DWORD number) {
    static const DWORD PLACES[4] = {1476, 1524, 1574, 1622};
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof FONT_OS2; i++) {
        to[i] = FONT_OS2[i];
    }
    for (i = 0; i < 4; i++) {
        DWORD rest = number;
        for (k = 8; k > 5; k--) {
            to[PLACES[i] + 2 * k - 1] = (unsigned char)('0' + rest % 10u);
            rest /= 10u;
        }
    }
    seal_face(to);
}

/* [`copy_face`] の族の名前。 */
static const U16 *face_name(DWORD number) {
    static U16 name[] = u"Kikizake 7e471000";
    DWORD k;
    for (k = 16; k > 13; k--) {
        name[k] = (U16)('0' + number % 10u);
        number /= 10u;
    }
    return name;
}

/* `size` バイトの `count` 個の中身を順に足し、番号 `numbers` の族が全て見つかる新しい集まり。番号が NULL なら、族が一つも無い集まり。
 *
 * Windows の書体の控えは、メモリの書体を渡し先の中の番地で見分ける。同じ番地を前に使った書体 (前のプロセスのものも) が控えに残ると、
 * 新しい中身の代わりに古い中身で答える。だから、合わない集まりは消さずに残し、別の番地で作り直す。 */
static GPOBJ gather(const unsigned char *const *given, const DWORD *numbers, int count, int size) {
    GPOBJ collection = NULL;
    DWORD tries;
    for (tries = 0; tries < 256; tries++) {
        int held = -1;
        int good = 0;
        int i;
        GdipNewPrivateFontCollection(&collection);
        for (i = 0; i < count; i++) {
            GdipPrivateAddMemoryFont(collection, given[i], size);
        }
        GdipGetFontCollectionFamilyCount(collection, &held);
        for (i = 0; i < count && numbers != NULL; i++) {
            GPOBJ family = NULL;
            if (GdipCreateFontFamilyFromName(face_name(numbers[i]), collection, &family) == 0) {
                GdipDeleteFontFamily(family);
                good++;
            }
        }
        if (held == good && good == (numbers == NULL ? 0 : count)) {
            break;
        }
    }
    refused("gathered", tries == 256);
    return collection;
}

#define ROWS 30

static unsigned char faces[8 + ROWS][sizeof FONT_OS2];

static GPOBJ family_of(GPOBJ collection, DWORD number) {
    GPOBJ family = (GPOBJ)UNSET;
    say_made("family", GdipCreateFontFamilyFromName(face_name(number), collection, &family), &family);
    return family;
}

static void nulls(void) {
    GPOBJ made = (GPOBJ)UNSET;
    GPOBJ list[1];
    U16 value;
    int count = -7;
    say_made("null.name", GdipCreateFontFamilyFromName(NULL, NULL, &made), &made);
    refused("null.name.out", GdipCreateFontFamilyFromName(face_name(0), NULL, NULL));
    say_made("absent", GdipCreateFontFamilyFromName(u"No such face 7e47", NULL, &made), &made);
    made = (GPOBJ)UNSET;
    say_made("null.clone", GdipCloneFontFamily(NULL, &made), &made);
    refused("null.delete", GdipDeleteFontFamily(NULL));
    refused("null.familyname", GdipGetFamilyName(NULL, NULL, 0));
    refused("null.em", GdipGetEmHeight(NULL, 0, &value));
    refused("null.ascent", GdipGetCellAscent(NULL, 0, &value));
    refused("null.descent", GdipGetCellDescent(NULL, 0, &value));
    refused("null.line", GdipGetLineSpacing(NULL, 0, &value));
    refused("null.style", GdipIsStyleAvailable(NULL, 0, &count));
    refused("null.installed", GdipNewInstalledFontCollection(NULL));
    refused("null.private", GdipNewPrivateFontCollection(NULL));
    refused("null.drop", GdipDeletePrivateFontCollection(NULL));
    made = NULL;
    say_made("null.drop.held", GdipDeletePrivateFontCollection(&made), &made);
    refused("null.memory", GdipPrivateAddMemoryFont(NULL, FONT_OS2, sizeof FONT_OS2));
    refused("null.file", GdipPrivateAddFontFile(NULL, u"gdipfam.ttf"));
    refused("null.count", GdipGetFontCollectionFamilyCount(NULL, &count));
    refused("null.list", GdipGetFontCollectionFamilyList(NULL, 1, list, &count));
    say_value("null.kept", 0, &count);
}

static void listed(GPOBJ collection, int sought) {
    GPOBJ list[6];
    int found = -7;
    DWORD i;
    for (i = 0; i < 6; i++) {
        list[i] = (GPOBJ)UNSET;
    }
    say_value("list", GdipGetFontCollectionFamilyList(collection, sought, list, &found), &found);
    for (i = 0; i < 6 && list[i] != (GPOBJ)UNSET; i++) {
        say_name(" at", list[i], 0x409);
    }
}

static void counted(const char *name, GPOBJ collection) {
    int count = -7;
    DWORD status = GdipGetFontCollectionFamilyCount(collection, &count);
    say_value(name, status, &count);
}

static void collections(void) {
    static const DWORD ORDER[4] = {305, 107, 200, 306};
    static const U16 *const NAMES[7] = {
        u"KIKIZAKE 7E471107", u"Kikizake 7e471107 ", u" Kikizake 7e471107", u"@Kikizake 7e471107", u"", u"Kikizake", u"Kikizake 7e471107 Regular",
    };
    static const DWORD LANGUAGES[6] = {0, 0x409, 0x411, 0x9, 0x400, 0x811};
    static const unsigned char TRASH[64] = {1, 2, 3};
    const unsigned char *given[4];
    GPOBJ collection = (GPOBJ)UNSET;
    GPOBJ family;
    GPOBJ again;
    GPOBJ graphics;
    GPOBJ font = NULL;
    GPOBJ made;
    int count;
    DWORD i;
    say_made("private", GdipNewPrivateFontCollection(&collection), &collection);
    counted("empty", collection);
    listed(collection, 3);
    made = (GPOBJ)UNSET;
    say_made("empty.find", GdipCreateFontFamilyFromName(face_name(107), collection, &made), &made);
    refused("add.null", GdipPrivateAddMemoryFont(collection, NULL, 16));
    refused("add.none", GdipPrivateAddMemoryFont(collection, FONT_OS2, 0));
    refused("add.negative", GdipPrivateAddMemoryFont(collection, FONT_OS2, -1));
    given[0] = TRASH;
    collection = gather(given, NULL, 1, sizeof TRASH);
    refused("add.trash", GdipPrivateAddMemoryFont(collection, TRASH, sizeof TRASH));
    for (i = 0; i < 4; i++) {
        copy_face(faces[i], ORDER[i]);
        given[i] = faces[i];
    }
    collection = gather(given, ORDER, 4, sizeof FONT_OS2);
    for (count = -1; count < 6; count++) {
        listed(collection, count);
    }
    refused("list.nofound", GdipGetFontCollectionFamilyList(collection, 1, &made, NULL));
    refused("list.nolist", GdipGetFontCollectionFamilyList(collection, 1, NULL, &count));
    refused("count.null", GdipGetFontCollectionFamilyCount(collection, NULL));

    family = family_of(collection, 107);
    for (i = 0; i < 7; i++) {
        made = (GPOBJ)UNSET;
        say_made("by", GdipCreateFontFamilyFromName(NAMES[i], collection, &made), &made);
        if (made == family) {
            refused("by.delete", GdipDeleteFontFamily(made));
        }
    }
    made = (GPOBJ)UNSET;
    say_made("elsewhere", GdipCreateFontFamilyFromName(face_name(107), NULL, &made), &made);
    for (i = 0; i < 6; i++) {
        say_name("name", family, LANGUAGES[i]);
    }
    refused("name.null", GdipGetFamilyName(family, NULL, 0));
    refused("em.null", GdipGetEmHeight(family, 0, NULL));
    refused("ascent.null", GdipGetCellAscent(family, 0, NULL));
    refused("descent.null", GdipGetCellDescent(family, 0, NULL));
    refused("line.null", GdipGetLineSpacing(family, 0, NULL));
    refused("style.null", GdipIsStyleAvailable(family, 0, NULL));
    refused("clone.null", GdipCloneFontFamily(family, NULL));

    gp_flush();
    /* 借りの数: 集まりが一つ、名前で探すたびと写すたびに一つ */
    again = (GPOBJ)UNSET;
    graphics = new_canvas(&made);
    say_made("clone", GdipCloneFontFamily(family, &again), &again);
    say_same("clone.same", again, family);
    GdipCreateFont(family, 0x41345678, 0, 3, &font);
    say_font("font", font, family);
    say_logfont("log", font, graphics);
    for (i = 0; i < 2; i++) {
        refused("family.delete", GdipDeleteFontFamily(family));
        say_cells("cells", family, 0);
    }
    say_font("font", font, family);
    refused("font.delete", GdipDeleteFont(font));
    say_same("found.again", family_of(collection, 107), family);

    /* 集まりを消しても、借りた族は残る */
    family = family_of(collection, 306);
    say_made("drop", GdipDeletePrivateFontCollection(&collection), &collection);
    say_cells("kept", family, 0);
    refused("kept.delete", GdipDeleteFontFamily(family));
}

static void cells(void) {
    /* usWinAscent、usWinDescent、hhea の三つ、fsSelection、OS/2 の typo の三つ、em */
    static const int GIVEN[ROWS][10] = {
        {200, 60, 200, -60, 0, 0x40, 210, -70, 33, 256},
        {200, 60, 250, -100, 30, 0x40, 210, -70, 33, 256},
        {200, 60, 150, -20, 50, 0x40, 210, -70, 33, 256},
        {200, 60, 200, 60, 10, 0x40, 210, -70, 33, 256},
        {200, 60, -20, -60, 5, 0x40, 210, -70, 33, 256},
        {200, 60, 200, -60, -50, 0x40, 210, -70, 33, 256},
        {200, 60, 0, 0, 0, 0x40, 210, -70, 33, 256},
        {200, 60, 250, -100, 30, 0xc0, 210, -70, 33, 256},
        {200, 60, 250, -100, 30, 0xc0, 55, 60, 30, 256},
        {200, 60, 250, -100, 30, 0xc0, -75, -70, 40, 256},
        {200, 60, 250, -100, 30, 0xc0, 0, 0, 0, 256},
        {200, 60, 250, -100, 30, 0xc0, 100, -50, -40, 256},
        {0, 0, 250, -100, 30, 0x40, 210, -70, 33, 256},
        {0, 0, -20, -60, 5, 0x40, 210, -70, 33, 256},
        {0, 0, 200, 60, 10, 0x40, 210, -70, 33, 256},
        {0, 0, 200, -32768, 7, 0x40, 210, -70, 33, 256},
        {0, 50, 200, -60, 7, 0x40, 210, -70, 33, 256},
        {50, 0, 200, -60, 7, 0x40, 210, -70, 33, 256},
        {40000, 100, 250, -100, 30, 0x40, 210, -70, 33, 256},
        {200, 65535, 250, -100, 30, 0x40, 210, -70, 33, 256},
        {100, 40000, 200, -60, 7, 0x40, 210, -70, 33, 256},
        {60, 40, 80, -30, 5, 0x40, 210, -70, 33, 2048},
        {60, 40, 80, -30, 5, 0x40, 210, -70, 33, 16},
        {60, 40, 80, -30, 5, 0x40, 210, -70, 33, 15},
        {60, 40, 80, -30, 5, 0x40, 210, -70, 33, 16384},
        {60, 40, 80, -30, 5, 0x40, 210, -70, 33, 65535},
        {200, 60, 250, -100, 30, 0xc0, 10, -5, -40, 256},
        {200, 60, 250, -100, 30, 0xc0, 10, -32768, 32767, 256},
        {0, 0, 0, 0, 0, 0x40, 210, -70, 33, 256},
        {0, 0, 100, -50, -200, 0x40, 210, -70, 33, 256},
    };
    DWORD i;
    for (i = 0; i < ROWS; i++) {
        GPOBJ collection;
        unsigned char *face = faces[8 + i];
        const unsigned char *given = face;
        const DWORD number = 400 + i;
        const int *row = GIVEN[i];
        GPOBJ family = NULL;
        DWORD k;
        copy_face(face, number);
        put_be(face + AT_OS2 + 74, (DWORD)row[0]);
        put_be(face + AT_OS2 + 76, (DWORD)row[1]);
        put_be(face + AT_HHEA + 4, (DWORD)row[2]);
        put_be(face + AT_HHEA + 6, (DWORD)row[3]);
        put_be(face + AT_HHEA + 8, (DWORD)row[4]);
        put_be(face + AT_OS2 + 62, (DWORD)row[5]);
        put_be(face + AT_OS2 + 68, (DWORD)row[6]);
        put_be(face + AT_OS2 + 70, (DWORD)row[7]);
        put_be(face + AT_OS2 + 72, (DWORD)row[8]);
        put_be(face + AT_HEAD + 18, (DWORD)row[9]);
        say("row");
        for (k = 0; k < 10; k++) {
            say(" ");
            say_hex((DWORD)row[k]);
        }
        seal_face(face);
        end_line();
        collection = gather(&given, &number, 1, sizeof FONT_OS2);
        family = family_of(collection, number);
        if (family != NULL) {
            say_cells("cells", family, 0);
        }
        if (i == 0) {
            say_cells("cells", family, 1);
            say_cells("cells", family, 3);
            say_cells("cells", family, -1);
            say_cells("cells", family, 0x7fffffff);
        }
        gp_flush();
    }
}

/* ファイルの書体を番号 `number` で作って加え、その族を返す。Windows の書体の控えは道筋で見分けるので、ファイルの名前も番号ごとに分ける。 */
static GPOBJ filed(GPOBJ collection, DWORD number) {
    char name[] = "gdipfam.0";
    U16 wide[10];
    DWORD written = 0;
    HANDLE file;
    DWORD i;
    name[8] = (char)('a' + number % 10u);
    for (i = 0; i < 10; i++) {
        wide[i] = (U16)name[i];
    }
    file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    copy_face(faces[6], number);
    WriteFile(file, faces[6], sizeof FONT_OS2, &written, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    refused("file.add", GdipPrivateAddFontFile(collection, wide));
    return family_of(collection, number);
}

/* ファイルの書体の族を初めて使う関数ごとの、最後のエラー。 */
static void first_uses(GPOBJ graphics) {
    DWORD i;
    for (i = 0; i < 9; i++) {
        GPOBJ collection = NULL;
        GPOBJ font = NULL;
        GPOBJ family;
        GPOBJ made = NULL;
        U16 name[33];
        U16 value = 0;
        BOOL available = 0;
        REAL height = 0;
        DWORD log[23];
        GdipNewPrivateFontCollection(&collection);
        family = filed(collection, 610 + i);
        say_dec(i);
        switch (i) {
        case 0: refused(" name", GdipGetFamilyName(family, name, 0)); break;
        case 1: refused(" style", GdipIsStyleAvailable(family, 0, &available)); break;
        case 2: refused(" ascent", GdipGetCellAscent(family, 0, &value)); break;
        case 3: refused(" descent", GdipGetCellDescent(family, 0, &value)); break;
        case 4: refused(" line", GdipGetLineSpacing(family, 0, &value)); break;
        case 5: refused(" clone", GdipCloneFontFamily(family, &made)); break;
        case 6: refused(" none", 0); break;
        case 7: refused(" none", 0); break;
        default: refused(" delete", GdipDeleteFontFamily(family)); break;
        }
        refused("  font", GdipCreateFont(family, 0x41345678, 0, 2, &font));
        if (i == 6) {
            refused("  log", GdipGetLogFontW(font, graphics, log));
        } else {
            refused("  height", GdipGetFontHeightGivenDPI(font, 0x42c00000, &height));
        }
        refused("  em", GdipGetEmHeight(family, 0, &value));
    }
}

/* 英語の名前の無い書体と、読めない em の書体。 */
static void odd(void) {
    static const DWORD LANGUAGES[4] = {0, 0x409, 0x411, 0x407};
    static const DWORD NUMBER = 501;
    const unsigned char *given[1] = {faces[4]};
    GPOBJ collection;
    GPOBJ family;
    DWORD i;
    copy_face(faces[4], NUMBER);
    for (i = 0; i < 8; i++) {
        unsigned char *record = faces[4] + AT_NAMES + 6 + 12 * i;
        if (record[1] == 3) {
            put_be(record + 4, 0x411);
        }
    }
    seal_face(faces[4]);
    collection = gather(given, &NUMBER, 1, sizeof FONT_OS2);
    family = family_of(collection, NUMBER);
    if (family != NULL) {
        for (i = 0; i < 4; i++) {
            say_name("japanese", family, LANGUAGES[i]);
        }
    }
    copy_face(faces[5], 502);
    put_be(faces[5] + AT_HEAD + 18, 0);
    seal_face(faces[5]);
    given[0] = faces[5];
    collection = gather(given, NULL, 1, sizeof FONT_OS2);
    family_of(collection, 502);
}

static void files(void) {
    HANDLE file = CreateFileA("gdipfam.ttf", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    GPOBJ collection = NULL;
    GPOBJ family;
    DWORD written = 0;
    copy_face(faces[6], 601);
    WriteFile(file, faces[6], sizeof FONT_OS2, &written, NULL);
    CloseHandle(file);
    file = CreateFileA("gdipfam.dat", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "this file holds no font", 23, &written, NULL);
    CloseHandle(file);
    file = CreateFileA("gdipfam.0", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    CloseHandle(file);
    GdipNewPrivateFontCollection(&collection);
    SetLastError(MARK);
    refused("file.null", GdipPrivateAddFontFile(collection, NULL));
    refused("file.absent", GdipPrivateAddFontFile(collection, u"gdipfam.absent"));
    refused("file.nodirectory", GdipPrivateAddFontFile(collection, u"gdipfam.absent\\gdipfam.ttf"));
    refused("file.directory", GdipPrivateAddFontFile(collection, u"."));
    refused("file.noname", GdipPrivateAddFontFile(collection, u""));
    refused("file.empty", GdipPrivateAddFontFile(collection, u"gdipfam.0"));
    refused("file.text", GdipPrivateAddFontFile(collection, u"gdipfam.dat"));
    counted("file.count", collection);
    refused("file.add", GdipPrivateAddFontFile(collection, u"gdipfam.ttf"));
    counted("file.count", collection);
    family = family_of(collection, 601);
    say_cells("file", family, 0);
    GdipDeletePrivateFontCollection(&collection);
    first_uses(new_canvas(&family));
}

void entry(void) {
    GPOBJ made = (GPOBJ)UNSET;
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    say_made("early.name", GdipCreateFontFamilyFromName(face_name(0), NULL, &made), &made);
    say_made("early.private", GdipNewPrivateFontCollection(&made), &made);
    token = gp_start();
    nulls();
    collections();
    gp_flush();
    cells();
    odd();
    files();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
