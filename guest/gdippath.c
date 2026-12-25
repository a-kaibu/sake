/*
 * GDI+ の道 (GpPath) の格子。
 *
 * 点と種類の並びから作った道を読み返し、長方形・楕円・多角形を足した道の点と種類、点の種類の 256 通りの受け取り、塗りの決まり、
 * 写し・やり直し、足りない長さ、NULL と正しくない引数を書く。値は全て REAL のビット列。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2(const REAL *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2I(const int *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipClonePath(GPOBJ path, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipResetPath(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, REAL *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipGetPathFillMode(GPOBJ path, int *fill);
IMPORT DWORD WINAPI GdipSetPathFillMode(GPOBJ path, int fill);
IMPORT DWORD WINAPI GdipAddPathEllipse(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipAddPathEllipseI(GPOBJ path, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipAddPathRectangle(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
IMPORT DWORD WINAPI GdipAddPathRectangleI(GPOBJ path, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipAddPathPolygon(GPOBJ path, const REAL *points, int count);
IMPORT DWORD WINAPI GdipAddPathPolygonI(GPOBJ path, const int *points, int count);

#define MOST 64u

static REAL got_points[2 * MOST + 2];
static unsigned char got_types[MOST + 1];

static void say_byte(DWORD value) {
    static const char DIGITS[] = "0123456789abcdef";
    char text[3];
    text[0] = DIGITS[(value >> 4) & 15u];
    text[1] = DIGITS[value & 15u];
    text[2] = 0;
    say(text);
}

/* 塗りの決まり、点の数、種類、点。 */
static void say_path(GPOBJ path) {
    int fill = 0x5555;
    int count = 0x5555;
    int i;
    DWORD status = GdipGetPathFillMode(path, &fill);
    say(" f");
    say_dec(status);
    say(":");
    say_hex((DWORD)fill);
    status = GdipGetPointCount(path, &count);
    say(" n");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    if (status != 0 || count < 0 || count > (int)MOST) {
        return;
    }
    status = GdipGetPathTypes(path, got_types, count);
    say(" t");
    say_dec(status);
    say(":");
    for (i = 0; status == 0 && i < count; i++) {
        say_byte(got_types[i]);
    }
    status = GdipGetPathPoints(path, got_points, count);
    say(" p");
    say_dec(status);
    say(":");
    if (status == 0) {
        say_words(got_points, 2u * (DWORD)count);
    }
}

static void shown(const char *name, GPOBJ path) {
    say(name);
    say("=");
    say_path(path);
    end_line();
}

/* 三つ (それ以上) の点と種類から作った道の答えと中身。 */
static void from_types(const char *name, const unsigned char *types, int count, int fill) {
    static const REAL POINTS[16] = {0, 0x80000000, 0x40490fdb, 0xc02df854, 0x7fc00000, 0x7f800000, 0x00000001, 0x461c4000,
                                    ONE, ONE, 0x40000000, 0x40000000, 0x40400000, 0xc0400000, 0x40800000, 0x3dcccccd};
    GPOBJ path = (GPOBJ)UNSET;
    int i;
    DWORD status;
    say(name);
    say(" ");
    for (i = 0; i < count; i++) {
        say_byte(types[i]);
    }
    say(" fill ");
    say_hex((DWORD)fill);
    say("=");
    status = GdipCreatePath2(POINTS, types, count, fill, &path);
    say_status(status);
    if (path == NULL || path == (GPOBJ)UNSET) {
        say(path == NULL ? " null" : " unset");
    } else {
        say_path(path);
        GdipDeletePath(path);
    }
    end_line();
}

static DWORD points_in(GPOBJ path) {
    int count = 0;
    GdipGetPointCount(path, &count);
    return (DWORD)count;
}

/* 種類 1 バイトの 256 通りを、点の列の一つの場所に置いて、道に入った点の数を書く。 */
static void every_type(void) {
    static const REAL POINTS[14] = {0};
    static const unsigned char AROUND[7][7] = {
        {0, 1, 1, 1, 1, 1, 1}, {0, 3, 3, 3, 1, 1, 1}, {0, 3, 3, 3, 3, 3, 3}, {0, 1, 0x81, 0, 1, 0x81, 0},
        {0, 1, 0x81, 1, 1, 1, 1}, {0, 1, 0x81, 3, 3, 3, 3}, {0, 0x81, 0x81, 1, 0, 1, 1},
    };
    DWORD set;
    DWORD at;
    DWORD type;
    for (set = 0; set < 7; set++) {
        for (at = 0; at < 7; at++) {
            say("types ");
            say_dec(set);
            say(".");
            say_dec(at);
            say("=");
            for (type = 0; type < 256; type++) {
                unsigned char types[7];
                GPOBJ path = NULL;
                DWORD i;
                for (i = 0; i < 7; i++) {
                    types[i] = AROUND[set][i];
                }
                types[at] = (unsigned char)type;
                GdipCreatePath2(POINTS, types, 7, 0, &path);
                say_dec(points_in(path));
                GdipDeletePath(path);
            }
            SetLastError(MARK);
            end_line();
        }
    }
}

/* INT の点から作った道。 */
static void from_whole(const unsigned char *types, int count, int fill) {
    static const int WHOLE[8] = {0, -1, 16777217, -16777219, 2147483647, -2147483647 - 1, 33554435, 7};
    GPOBJ path = (GPOBJ)UNSET;
    say("whole ");
    say_hex((DWORD)count);
    say(" fill ");
    say_hex((DWORD)fill);
    say("=");
    say_status(GdipCreatePath2I(WHOLE, types, count, fill, &path));
    if (path == NULL || path == (GPOBJ)UNSET) {
        say(path == NULL ? " null" : " unset");
    } else {
        say_path(path);
        GdipDeletePath(path);
    }
    end_line();
}

static void whole_points(void) {
    static const unsigned char LINES[4] = {0x20, 1, 1, 0x81};
    static const unsigned char SHORT[4] = {0x33, 1, 1, 1};
    int count;
    for (count = -1; count < 5; count++) {
        from_whole(LINES, count, 1);
        from_whole(LINES, count, 2);
    }
    from_whole(SHORT, 4, 0);
}

/* 長さ 1 から 5 の、KINDS の種類の全ての並び: 点が入れば 1、空の道になれば 0。 */
static void every_list(void) {
    static const REAL POINTS[10] = {0};
    static const unsigned char KINDS[6] = {0, 1, 3, 0x80, 0x81, 0x83};
    int count;
    for (count = 1; count < 6; count++) {
        DWORD total = 1;
        DWORD list;
        int i;
        for (i = 0; i < count; i++) {
            total *= 6;
        }
        for (list = 0; list < total; list++) {
            unsigned char types[5];
            GPOBJ path = NULL;
            DWORD left = list;
            for (i = count - 1; i >= 0; i--) {
                types[i] = KINDS[left % 6];
                left /= 6;
            }
            if (list % 216 == 0) {
                say(list == 0 ? "lists " : "      ");
                say_dec((DWORD)count);
                say("=");
            }
            GdipCreatePath2(POINTS, types, count, 0, &path);
            say(points_in(path) == 0 ? "0" : "1");
            GdipDeletePath(path);
            if (list % 216 == 215 || list + 1 == total) {
                end_line();
            }
        }
    }
    SetLastError(MARK);
}

static void made_from_types(void) {
    static const unsigned char LISTS[20][8] = {
        {0, 1, 1, 1}, {0, 3, 3, 3}, {0, 3, 3, 3, 3, 3, 0x83}, {0, 3, 3, 1}, {1, 1, 1, 1}, {0, 0, 0, 0}, {0x80, 1, 1, 1}, {0, 1, 0x81, 1},
        {0, 1, 0x81, 0}, {0, 0x21, 0x51, 0x91}, {3, 3, 3, 3}, {0, 1, 2, 3}, {0, 3, 3, 0x83}, {0, 3, 0x83, 3},
        {0, 0x81, 0x81, 1}, {0, 0x81, 3, 3, 3, 3}, {0x81, 1, 0x81, 0xf3, 1}, {0xff, 3, 3, 0x83, 0x82, 0x21, 0x80, 1}, {0x7a, 1}, {0x83},
    };
    static const int COUNTS[20] = {4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 5, 8, 2, 1};
    static const int FILLS[6] = {0, 1, 2, -1, 0x7fffffff, 4};
    DWORD i;
    int count;
    for (i = 0; i < 20; i++) {
        from_types("made", LISTS[i], COUNTS[i], 0);
    }
    for (count = -1; count < 8; count++) {
        from_types("lines", LISTS[0], count < 5 ? count : 4, 1);
        from_types("beziers", LISTS[2], count, 1);
    }
    for (i = 0; i < 6; i++) {
        from_types("fill", LISTS[0], 2, FILLS[i]);
    }
}

/* 長方形と楕円の (x, y, 幅, 高さ)。 */
#define BOXES 26u
static REAL boxes[BOXES + 40][4] = {
    {0, 0, ONE, ONE},
    {0x41200000, 0x41a00000, 0x41f00000, 0x42200000},
    {0x3dcccccd, 0x3e4ccccd, 0x40490fdb, 0x402df854},
    {0xbf000000, 0x3e800000, 0xc0490fdb, 0x402df854},
    {0xbf000000, 0x3e800000, 0x40490fdb, 0xc02df854},
    {0, 0, 0, ONE},
    {0, 0, ONE, 0},
    {0, 0, 0, 0},
    {ONE, ONE, 0x33ffffff, ONE},
    {ONE, ONE, 0x34000000, ONE},
    {ONE, ONE, 0x34000001, ONE},
    {ONE, ONE, ONE, 0x33ffffff},
    {ONE, ONE, ONE, 0x34000000},
    {ONE, ONE, ONE, 0x34000001},
    {0, 0, 0x34000001, 0x34000001},
    {0, 0, 0x80000000, ONE},
    {0x4b800000, 0x4b800000, ONE, ONE},
    {0x7f7fffff, 0, 0x7f7fffff, ONE},
    {0x7fc00000, 0, ONE, ONE},
    {0, 0, 0x7fc00000, ONE},
    {0, 0, ONE, 0x7fc00000},
    {0, 0, 0x7f800000, ONE},
    {0, 0, ONE, 0xff800000},
    {0xff800000, 0, 0x7f800000, ONE},
    {0x80000000, 0x80000000, ONE, ONE},
    {0, 0, 0x00000001, 0x7f000000},
};

typedef DWORD(WINAPI *BOX)(GPOBJ path, REAL x, REAL y, REAL width, REAL height);
typedef DWORD(WINAPI *BOX_I)(GPOBJ path, int x, int y, int width, int height);

static void box(const char *name, BOX add, const REAL *at) {
    GPOBJ path = NULL;
    GdipCreatePath(0, &path);
    say(name);
    say_words(at, 4);
    say("=");
    say_status(add(path, at[0], at[1], at[2], at[3]));
    say_path(path);
    end_line();
    GdipDeletePath(path);
}

static void box_i(const char *name, BOX_I add, const int *at) {
    GPOBJ path = NULL;
    GdipCreatePath(0, &path);
    say(name);
    say_words((const DWORD *)at, 4);
    say("=");
    say_status(add(path, at[0], at[1], at[2], at[3]));
    say_path(path);
    end_line();
    GdipDeletePath(path);
}

static void all_boxes(void) {
    static const int WHOLE[8][4] = {{0, 0, 1, 1}, {10, 20, 30, 40}, {-7, 3, -9, 11}, {-7, 3, 9, -11}, {5, 5, 0, 5}, {5, 5, 5, 0}, {16777217, -16777217, 3, 7}, {2147483647, -2147483647 - 1, 2147483647, 1}};
    DWORD i;
    DWORD j;
    for (i = BOXES; i < BOXES + 40; i++) {
        for (j = 0; j < 4; j++) {
            boxes[i][j] = random_real(120, 136) & (j < 2 ? 0xffffffffu : 0x7fffffffu);
        }
    }
    for (i = 0; i < BOXES + 40; i++) {
        box("rectangle", GdipAddPathRectangle, boxes[i]);
        box("ellipse", GdipAddPathEllipse, boxes[i]);
    }
    for (i = 0; i < 8; i++) {
        box_i("rectangle_i", GdipAddPathRectangleI, WHOLE[i]);
        box_i("ellipse_i", GdipAddPathEllipseI, WHOLE[i]);
    }
}

static const REAL CORNERS[12][10] = {
    {0, 0, ONE, 0, ONE, ONE, 0, ONE, 0x40000000, 0x40000000},
    {0, 0, ONE, 0, ONE, ONE, 0, 0, ONE, ONE},                                   /* 四つ目が一つ目と同じ */
    {ONE, ONE, 0, 0, 0x40000000, 0, 0x40000000, ONE, ONE, ONE},                 /* 五つ目が一つ目と同じ */
    {0, 0, ONE, 0, 0, 0, ONE, ONE, 0, 0},                                       /* 三つ目が一つ目と同じ */
    {0, 0, ONE, 0, ONE, ONE, 0x33000000, 0, 0x33000000, 0x33000000},            /* 一つ目のすぐ隣 */
    {0, 0, ONE, 0, ONE, ONE, 0x80000000, 0x80000000, 0x80000000, 0},            /* -0 */
    {0x7fc00000, 0, ONE, 0, ONE, ONE, 0x7fc00000, 0, 0x7fc00000, 0},            /* NaN */
    {ONE, ONE, ONE, ONE, ONE, ONE, ONE, ONE, ONE, ONE},
    {ONE, ONE, ONE, ONE, 0, 0, 0x40000000, 0, 0, ONE},                          /* 二つ目が一つ目と同じ */
    {ONE, ONE, 0, 0, 0x40000000, 0, 0x3f800001, ONE, 0x3f800001, 0x3f7fffff},
    {0x7f800000, ONE, 0, 0, ONE, 0, 0x7f800000, ONE, 0x7f800000, ONE},
    {0, 0, ONE, 0, ONE, ONE, 0, 0, 0, 0},                                       /* 四つ目も五つ目も一つ目と同じ */
};

static void polygons(void) {
    static const int WHOLE[3][10] = {{0, 0, 4, 0, 4, 4, 0, 0, 7, 7}, {1, 2, 3, 4, 16777217, 6, 7, 8, 1, 2}, {-1, -2, 2147483647, 4, 5, -2147483647 - 1, -1, -2, 9, 9}};
    DWORD i;
    int count;
    for (i = 0; i < 12; i++) {
        for (count = -1; count < 6; count++) {
            GPOBJ path = NULL;
            GdipCreatePath(1, &path);
            say("polygon ");
            say_dec(i);
            say(".");
            say_hex((DWORD)count);
            say("=");
            say_status(GdipAddPathPolygon(path, CORNERS[i], count));
            say_path(path);
            end_line();
            GdipDeletePath(path);
        }
    }
    for (i = 0; i < 3; i++) {
        for (count = -1; count < 6; count++) {
            GPOBJ path = NULL;
            GdipCreatePath(1, &path);
            say("polygon_i ");
            say_dec(i);
            say(".");
            say_hex((DWORD)count);
            say("=");
            say_status(GdipAddPathPolygonI(path, WHOLE[i], count));
            say_path(path);
            end_line();
            GdipDeletePath(path);
        }
    }
}

/* 開いたままの道へ足す: 初めの点が新しい図形を始めるか。 */
static void onto_open(void) {
    static const REAL POINTS[8] = {0, 0, ONE, 0, ONE, ONE, 0, ONE};
    static const unsigned char TYPES[4] = {0, 1, 1, 1};
    static const unsigned char STARTS[4] = {0, 1, 0x81, 0};
    static const unsigned char ODD[4] = {0, 0x21, 0x41, 0x11};
    const unsigned char *lists[3];
    DWORD list;
    lists[0] = TYPES;
    lists[1] = STARTS;
    lists[2] = ODD;
    for (list = 0; list < 3; list++) {
        GPOBJ path = NULL;
        GPOBJ other = NULL;
        GdipCreatePath2(POINTS, lists[list], 4, 1, &path);
        shown("open", path);
        refused("open.polygon", GdipAddPathPolygon(path, POINTS, 3));
        shown("open.polygon", path);
        refused("open.rectangle", GdipAddPathRectangle(path, 0, ONE, ONE, ONE));
        shown("open.rectangle", path);
        refused("open.rectangle.empty", GdipAddPathRectangle(path, 0, ONE, 0, ONE));
        refused("open.ellipse", GdipAddPathEllipse(path, 0, ONE, ONE, ONE));
        shown("open.ellipse", path);
        refused("open.clone", GdipClonePath(path, &other));
        refused("open.reset", GdipResetPath(path));
        shown("open.reset", path);
        shown("open.other", other);
        refused("open.again", GdipAddPathRectangle(path, 0, ONE, ONE, ONE));
        shown("open.again", path);
        refused("open.fill", GdipSetPathFillMode(other, 0));
        shown("open.filled", other);
        GdipDeletePath(path);
        GdipDeletePath(other);
    }
}

/* 出力の長さが足りないとき、余るとき。 */
static void lengths(void) {
    static const REAL POINTS[6] = {0, ONE, 0x40000000, 0x40400000, 0x40800000, 0x40a00000};
    static const unsigned char TYPES[3] = {0, 1, 0x81};
    GPOBJ path[2] = {NULL, NULL};
    DWORD which;
    int count;
    int i;
    GdipCreatePath2(POINTS, TYPES, 3, 0, &path[0]);
    GdipCreatePath(0, &path[1]);
    for (which = 0; which < 2; which++) {
        for (count = -2; count < 6; count++) {
            for (i = 0; i < 12; i++) {
                got_points[i] = UNSET;
            }
            for (i = 0; i < 6; i++) {
                got_types[i] = 0xcc;
            }
            say("length ");
            say_dec(which);
            say(".");
            say_hex((DWORD)count);
            say("=");
            say_status(GdipGetPathPoints(path[which], got_points, count));
            say_words(got_points, 10);
            say(" ");
            say_status(GdipGetPathTypes(path[which], got_types, count));
            say(" ");
            for (i = 0; i < 6; i++) {
                say_byte(got_types[i]);
            }
            end_line();
        }
        refused("length.null", GdipGetPathPoints(path[which], NULL, 3));
        refused("length.null_short", GdipGetPathPoints(path[which], NULL, 0));
        refused("length.types_null", GdipGetPathTypes(path[which], NULL, 3));
        refused("length.types_null_short", GdipGetPathTypes(path[which], NULL, 0));
        GdipDeletePath(path[which]);
    }
}

static void fills(void) {
    static const int FILLS[8] = {0, 1, 2, 3, -1, 0x100, 0x7fffffff, 0};
    GPOBJ path = NULL;
    DWORD i;
    for (i = 0; i < 8; i++) {
        path = (GPOBJ)UNSET;
        say("create ");
        say_hex((DWORD)FILLS[i]);
        say("=");
        say_status(GdipCreatePath(FILLS[i], &path));
        if (path != NULL && path != (GPOBJ)UNSET) {
            say_path(path);
            GdipDeletePath(path);
        } else {
            say(path == NULL ? " null" : " unset");
        }
        end_line();
    }
    GdipCreatePath(1, &path);
    for (i = 0; i < 8; i++) {
        refused("set_fill", GdipSetPathFillMode(path, FILLS[i]));
        shown("set_fill", path);
    }
    refused("reset", GdipResetPath(path));
    shown("reset", path);
    GdipSetPathFillMode(path, 1);
    GdipResetPath(path);
    shown("reset.winding", path);
    GdipDeletePath(path);
}

/* NULL と、起きていないときの答え。path は NULL か、起きているときの道。 */
static void refusals(GPOBJ path) {
    static const REAL POINTS[6] = {0, ONE, 0x40000000, 0x40400000, 0x40800000, 0x40a00000};
    static const int WHOLE[6] = {0, 1, 2, 3, 4, 5};
    static const unsigned char TYPES[3] = {0, 1, 1};
    static const unsigned char WRONG[3] = {1, 1, 1};
    GPOBJ got = (GPOBJ)UNSET;
    int whole = 0x5555;
    refused("create.null_out", GdipCreatePath(0, NULL));
    refused("create2.null_points", GdipCreatePath2(NULL, TYPES, 3, 0, &got));
    refused("create2.null_types", GdipCreatePath2(POINTS, NULL, 3, 0, &got));
    refused("create2.null_out", GdipCreatePath2(POINTS, TYPES, 3, 0, NULL));
    refused("create2i.null_points", GdipCreatePath2I(NULL, TYPES, 3, 0, &got));
    refused("create2i.null_types", GdipCreatePath2I(WHOLE, NULL, 3, 0, &got));
    refused("create2i.null_out", GdipCreatePath2I(WHOLE, TYPES, 3, 0, NULL));
    refused("create2i.negative", GdipCreatePath2I(WHOLE, TYPES, -1, 0, &got));
    refused("create2i.zero", GdipCreatePath2I(WHOLE, TYPES, 0, 0, &got));
    refused("got.unset", got == (GPOBJ)UNSET);
    refused("got.null", got == NULL);
    got = (GPOBJ)UNSET;
    refused("create2i.wrong", GdipCreatePath2I(WHOLE, WRONG, 3, 0, &got));
    refused("got.unset", got == (GPOBJ)UNSET);
    refused("got.null", got == NULL);
    got = (GPOBJ)UNSET;
    refused("clone.null", GdipClonePath(NULL, &got));
    refused("got.unset", got == (GPOBJ)UNSET);
    refused("delete.null", GdipDeletePath(NULL));
    refused("reset.null", GdipResetPath(NULL));
    refused("count.null", GdipGetPointCount(NULL, &whole));
    refused("points.null", GdipGetPathPoints(NULL, got_points, 3));
    refused("types.null", GdipGetPathTypes(NULL, got_types, 3));
    refused("fill.null", GdipGetPathFillMode(NULL, &whole));
    refused("whole.unset", whole == 0x5555);
    refused("set_fill.null", GdipSetPathFillMode(NULL, 0));
    refused("ellipse.null", GdipAddPathEllipse(NULL, 0, 0, ONE, ONE));
    refused("ellipse_i.null", GdipAddPathEllipseI(NULL, 0, 0, 1, 1));
    refused("rectangle.null", GdipAddPathRectangle(NULL, 0, 0, ONE, ONE));
    refused("rectangle_i.null", GdipAddPathRectangleI(NULL, 0, 0, 1, 1));
    refused("polygon.null", GdipAddPathPolygon(NULL, POINTS, 3));
    refused("polygon_i.null", GdipAddPathPolygonI(NULL, WHOLE, 3));
    refused("polygon_i.null_negative", GdipAddPathPolygonI(NULL, WHOLE, -1));
    if (path != NULL) {
        refused("clone.null_out", GdipClonePath(path, NULL));
        refused("count.null_out", GdipGetPointCount(path, NULL));
        refused("fill.null_out", GdipGetPathFillMode(path, NULL));
        refused("polygon.null_points", GdipAddPathPolygon(path, NULL, 3));
        refused("polygon.null_none", GdipAddPathPolygon(path, NULL, 0));
        refused("polygon_i.null_none", GdipAddPathPolygonI(path, NULL, 0));
        shown("refused", path);
    }
}

static void stopped(const char *when) {
    static const REAL POINTS[4] = {0, 0, ONE, ONE};
    static const int WHOLE[4] = {0, 0, 1, 1};
    static const unsigned char TYPES[2] = {0, 1};
    GPOBJ got = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("create", GdipCreatePath(0, &got));
    refused("create2", GdipCreatePath2(POINTS, TYPES, 2, 0, &got));
    refused("create2i", GdipCreatePath2I(WHOLE, TYPES, 2, 0, &got));
    refused("got.unset", got == (GPOBJ)UNSET);
    refusals(NULL);
}

void entry(void) {
    DWORD token;
    GPOBJ path = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippath: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    fills();
    made_from_types();
    every_type();
    every_list();
    whole_points();
    all_boxes();
    polygons();
    onto_open();
    lengths();
    say("refusals\r\n");
    GdipCreatePath(1, &path);
    refusals(path);
    refused("delete", GdipDeletePath(path));
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdippath: end\r\n");
    gp_flush();
    ExitProcess(42);
}
