/*
 * GDI+ の線の端 (GpCustomLineCap と GpAdjustableArrowCap) の格子。
 *
 * 塗りと線の道から作れるかどうか、全ての読み出し、矢じりの高さ・幅・中の切れ込み・塗りを変えたときの底の引っ込み、範囲の外の値、
 * 写し、種類の違う端への関数、NULL と正しくない引数を書く。値は全て REAL のビット列。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2(const REAL *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipCreateCustomLineCap(GPOBJ fill, GPOBJ stroke, int base, REAL inset, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteCustomLineCap(GPOBJ cap);
IMPORT DWORD WINAPI GdipCloneCustomLineCap(GPOBJ cap, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetCustomLineCapType(GPOBJ cap, int *type);
IMPORT DWORD WINAPI GdipSetCustomLineCapStrokeCaps(GPOBJ cap, int start, int end);
IMPORT DWORD WINAPI GdipGetCustomLineCapStrokeCaps(GPOBJ cap, int *start, int *end);
IMPORT DWORD WINAPI GdipSetCustomLineCapStrokeJoin(GPOBJ cap, int join);
IMPORT DWORD WINAPI GdipGetCustomLineCapStrokeJoin(GPOBJ cap, int *join);
IMPORT DWORD WINAPI GdipSetCustomLineCapBaseCap(GPOBJ cap, int base);
IMPORT DWORD WINAPI GdipGetCustomLineCapBaseCap(GPOBJ cap, int *base);
IMPORT DWORD WINAPI GdipSetCustomLineCapBaseInset(GPOBJ cap, REAL inset);
IMPORT DWORD WINAPI GdipGetCustomLineCapBaseInset(GPOBJ cap, REAL *inset);
IMPORT DWORD WINAPI GdipSetCustomLineCapWidthScale(GPOBJ cap, REAL scale);
IMPORT DWORD WINAPI GdipGetCustomLineCapWidthScale(GPOBJ cap, REAL *scale);
IMPORT DWORD WINAPI GdipCreateAdjustableArrowCap(REAL height, REAL width, BOOL filled, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapHeight(GPOBJ cap, REAL height);
IMPORT DWORD WINAPI GdipGetAdjustableArrowCapHeight(GPOBJ cap, REAL *height);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapWidth(GPOBJ cap, REAL width);
IMPORT DWORD WINAPI GdipGetAdjustableArrowCapWidth(GPOBJ cap, REAL *width);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapMiddleInset(GPOBJ cap, REAL inset);
IMPORT DWORD WINAPI GdipGetAdjustableArrowCapMiddleInset(GPOBJ cap, REAL *inset);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapFillState(GPOBJ cap, BOOL filled);
IMPORT DWORD WINAPI GdipGetAdjustableArrowCapFillState(GPOBJ cap, BOOL *filled);

typedef DWORD(WINAPI *GET)(GPOBJ cap, DWORD *value);
typedef DWORD(WINAPI *SET)(GPOBJ cap, DWORD value);

static void got(const char *name, GET get, GPOBJ cap) {
    DWORD value = UNSET;
    say(" ");
    say(name);
    say(":");
    say_status(get(cap, &value));
    say_words(&value, 1);
}

static void say_cap(GPOBJ cap, BOOL arrow) {
    int caps[2] = {0x5555, 0x5555};
    got("type", (GET)GdipGetCustomLineCapType, cap);
    got("base", (GET)GdipGetCustomLineCapBaseCap, cap);
    got("inset", GdipGetCustomLineCapBaseInset, cap);
    got("scale", GdipGetCustomLineCapWidthScale, cap);
    got("join", (GET)GdipGetCustomLineCapStrokeJoin, cap);
    say(" caps:");
    say_status(GdipGetCustomLineCapStrokeCaps(cap, &caps[0], &caps[1]));
    say_words((const DWORD *)caps, 2);
    if (arrow) {
        got("height", GdipGetAdjustableArrowCapHeight, cap);
        got("width", GdipGetAdjustableArrowCapWidth, cap);
        got("middle", GdipGetAdjustableArrowCapMiddleInset, cap);
        got("filled", (GET)GdipGetAdjustableArrowCapFillState, cap);
    }
}

static void shown(const char *name, GPOBJ cap, BOOL arrow) {
    say(name);
    say("=");
    say_cap(cap, arrow);
    end_line();
}

static void set(const char *name, SET change, GPOBJ cap, DWORD value, BOOL arrow) {
    say(name);
    say(" ");
    say_hex(value);
    say("=");
    say_status(change(cap, value));
    say_cap(cap, arrow);
    end_line();
}

#define NEG_ONE 0xbf800000u

/* 道の形: 点の数と、x と y の並び。 */
#define SHAPES 24u
static const REAL SHAPE[SHAPES][8] = {
    {NEG_ONE, NEG_ONE, 0, 0, ONE, NEG_ONE, 0, 0},                                          /* 三角 */
    {ONE, ONE, 0x40000000, 0x40000000, 0x40400000, ONE, 0, 0},                             /* 軸の右 */
    {NEG_ONE, ONE, 0, 0, ONE, ONE, 0, 0},                                                  /* 軸の上 */
    {0xbf000000, 0xbf000000, 0x3f000000, 0xbf000000, 0x3f000000, 0x3f000000, 0xbf000000, 0x3f000000}, /* 四角 */
    {NEG_ONE, 0xc0400000, 0x3e99999a, 0xbf333333, 0x40000000, 0xc0a00000, 0, 0},
    {0, 0, 0, NEG_ONE, 0, 0xc0000000, 0, 0},                                               /* 軸の上の線 */
    {0x33000000, NEG_ONE, 0, NEG_ONE, 0xb3000000, NEG_ONE, 0, 0},                          /* とても細い */
    {0x33ffffff, NEG_ONE, 0, 0, 0xb3ffffff, NEG_ONE, 0, 0},                                /* dx が 2^-23 の手前 */
    {0x34000000, NEG_ONE, 0, 0, 0xb4000000, NEG_ONE, 0, 0},                                /* dx が 2^-23 */
    {0xbf800000, 0xb3ffffff, 0, 0, ONE, 0xb3ffffff, 0, 0},                                 /* 長さが 2^-23 の手前 */
    {0xbf800000, 0xb4000000, 0, 0, ONE, 0xb4000000, 0, 0},                                 /* 長さが 2^-23 */
    {0xbf800000, 0xb4000001, 0, 0, ONE, 0xb4000001, 0, 0},
    {0x33000000, 0xc0000000, 0x40000000, 0, ONE, ONE, 0, 0},                               /* 端が軸のすぐ右 */
    {0x34400000, 0xc0000000, 0x40000000, 0, ONE, ONE, 0, 0},                               /* 端が軸の少し右 */
    {0x35000000, 0xc0000000, ONE, 0, 0x40000000, ONE, 0, 0},
    {0x7fc00000, NEG_ONE, 0, 0, ONE, NEG_ONE, 0, 0},
    {NEG_ONE, 0x7fc00000, 0, 0, ONE, NEG_ONE, 0, 0},
    {NEG_ONE, 0xff800000, 0, 0, ONE, NEG_ONE, 0, 0},
    {0xff800000, NEG_ONE, 0, 0, ONE, NEG_ONE, 0, 0},
    {NEG_ONE, 0, ONE, NEG_ONE, 0x40000000, ONE, 0, 0},                                     /* 一つの辺だけが軸を横切る */
    {0x40400000, 0xc0800000, 0x40800000, 0xc0a00000, 0xc0800000, 0x3dcccccd, 0, 0},
    {0xbf000000, 0, 0x3f000000, 0, 0x3f000000, NEG_ONE, 0xbf000000, NEG_ONE},
    {0x7f000000, 0xff000000, 0xff000000, 0xff000000, 0, ONE, 0, 0},                        /* dx があふれる */
    {0, NEG_ONE, 0, 0, ONE, ONE, 0, 0},
};

static GPOBJ path_of(const REAL *points, int count, BOOL closed) {
    unsigned char types[4];
    GPOBJ path = NULL;
    int i;
    for (i = 0; i < 4; i++) {
        types[i] = i == 0 ? 0 : 1;
    }
    if (closed && count > 0) {
        types[count - 1] |= 0x80;
    }
    GdipCreatePath2(points, types, count, 0, &path);
    return path;
}

static void made_of(const char *name, GPOBJ fill, GPOBJ stroke, int base, REAL inset) {
    GPOBJ cap = (GPOBJ)UNSET;
    say(name);
    say(" ");
    say_hex((DWORD)base);
    say(" ");
    say_hex(inset);
    say("=");
    say_status(GdipCreateCustomLineCap(fill, stroke, base, inset, &cap));
    if (cap == NULL || cap == (GPOBJ)UNSET) {
        say(cap == NULL ? " null" : " unset");
    } else {
        say_cap(cap, FALSE);
        GdipDeleteCustomLineCap(cap);
    }
    end_line();
}

static void from_paths(void) {
    DWORD shape;
    int count;
    int closed;
    for (shape = 0; shape < SHAPES; shape++) {
        for (closed = 0; closed < 2; closed++) {
            for (count = 0; count < 5; count++) {
                GPOBJ path = path_of(SHAPE[shape], count, closed);
                say("shape ");
                say_dec(shape);
                say(closed ? "c" : "o");
                say_dec((DWORD)count);
                say(" ");
                made_of("fill", path, NULL, 0, 0);
                if (shape < 2 || shape == 15 || shape == 22) {
                    say("shape ");
                    say_dec(shape);
                    say(closed ? "c" : "o");
                    say_dec((DWORD)count);
                    say(" ");
                    made_of("stroke", NULL, path, 1, 0x3f000000);
                }
                GdipDeletePath(path);
            }
        }
    }
}

/* 疑似乱数の三角と四角の、塗りの長さが 2^-23 に届くか。 */
static void random_fills(void) {
    DWORD i;
    DWORD j;
    for (i = 0; i < 200; i++) {
        REAL points[8];
        GPOBJ path;
        GPOBJ cap = NULL;
        for (j = 0; j < 8; j++) {
            points[j] = random_real(i < 100 ? 120 : 100, i < 100 ? 130 : 106);
        }
        path = path_of(points, (i & 1u) ? 3 : 4, (i & 2u) != 0);
        say("random ");
        say_dec(i);
        say("=");
        say_status(GdipCreateCustomLineCap(path, NULL, 0, 0, &cap));
        end_line();
        GdipDeleteCustomLineCap(cap);
        SetLastError(MARK);
        GdipDeletePath(path);
    }
}

static void bases(void) {
    static const int BASES[14] = {0, 1, 2, 3, 4, 0x10, 0x11, 0x12, 0x13, 0x14, 0xff, -1, 0xf0, 0x7fffffff};
    static const REAL INSETS[8] = {0, ONE, 0xc0000000, 0x7fc00000, 0x7f800000, 0x80000000, 0x00000001, 0x7f7fffff};
    GPOBJ fill = path_of(SHAPE[0], 3, TRUE);
    GPOBJ stroke = path_of(SHAPE[0], 3, FALSE);
    GPOBJ bad = path_of(SHAPE[1], 3, TRUE);
    GPOBJ one = path_of(SHAPE[0], 1, FALSE);
    GPOBJ empty = NULL;
    GPOBJ cap = NULL;
    DWORD i;
    DWORD j;
    GdipCreatePath(0, &empty);
    for (i = 0; i < 14; i++) {
        made_of("base", fill, NULL, BASES[i], ONE);
        made_of("base.stroke", NULL, stroke, BASES[i], ONE);
    }
    for (i = 0; i < 8; i++) {
        made_of("inset", fill, NULL, 0, INSETS[i]);
    }
    made_of("both", fill, stroke, 2, ONE);
    made_of("both.bad", bad, stroke, 2, ONE);
    made_of("both.one", fill, one, 2, ONE);
    made_of("both.one_fill", one, stroke, 2, ONE);
    made_of("both.bad_one", bad, one, 2, ONE);
    made_of("both.empty", empty, stroke, 2, ONE);
    made_of("both.fill_empty", fill, empty, 2, ONE);
    made_of("empty", empty, NULL, 2, ONE);
    made_of("empty.stroke", NULL, empty, 2, ONE);
    GdipCreateCustomLineCap(NULL, stroke, 2, ONE, &cap);
    for (i = 0; i < 14; i++) {
        set("set.base", (SET)GdipSetCustomLineCapBaseCap, cap, (DWORD)BASES[i], FALSE);
        set("set.join", (SET)GdipSetCustomLineCapStrokeJoin, cap, (DWORD)BASES[i], FALSE);
        for (j = 0; j < 14; j += 3) {
            say("set.caps ");
            say_hex((DWORD)BASES[i]);
            say(" ");
            say_hex((DWORD)BASES[j]);
            say("=");
            say_status(GdipSetCustomLineCapStrokeCaps(cap, BASES[i], BASES[j]));
            say_cap(cap, FALSE);
            end_line();
        }
    }
    for (i = 0; i < 8; i++) {
        set("set.inset", GdipSetCustomLineCapBaseInset, cap, INSETS[i], FALSE);
        set("set.scale", GdipSetCustomLineCapWidthScale, cap, INSETS[i], FALSE);
    }
    GdipDeleteCustomLineCap(cap);
    GdipDeletePath(fill);
    GdipDeletePath(stroke);
    GdipDeletePath(bad);
    GdipDeletePath(one);
    GdipDeletePath(empty);
}

static void arrows(void) {
    static const REAL SIZES[12] = {0, ONE, 0x40400000, 0xbf000000, 0x80000000, 0x7fc00000, 0x7f800000, 0x7f7fffff, 0x00000001, 0x3dcccccd, 0x33800000, 0xff800000};
    static const DWORD STATES[4] = {0, 1, 2, 0xffffffff};
    DWORD i;
    DWORD j;
    for (i = 0; i < 12; i++) {
        for (j = 0; j < 12; j++) {
            GPOBJ cap = (GPOBJ)UNSET;
            say("arrow ");
            say_hex(SIZES[i]);
            say(" ");
            say_hex(SIZES[j]);
            say("=");
            say_status(GdipCreateAdjustableArrowCap(SIZES[i], SIZES[j], (BOOL)(j & 1u), &cap));
            if (cap == NULL || cap == (GPOBJ)UNSET) {
                say(cap == NULL ? " null" : " unset");
            } else {
                say_cap(cap, TRUE);
                GdipDeleteCustomLineCap(cap);
            }
            end_line();
        }
    }
    for (i = 0; i < 4; i++) {
        GPOBJ cap = NULL;
        GdipCreateAdjustableArrowCap(0x40400000, 0x40000000, (BOOL)STATES[i], &cap);
        shown("arrow.state", cap, TRUE);
        for (j = 0; j < 12; j++) {
            set("arrow.height", GdipSetAdjustableArrowCapHeight, cap, SIZES[j], TRUE);
            set("arrow.width", GdipSetAdjustableArrowCapWidth, cap, SIZES[(j * 5u + 1u) % 12u], TRUE);
            set("arrow.middle", GdipSetAdjustableArrowCapMiddleInset, cap, SIZES[j], TRUE);
        }
        for (j = 0; j < 4; j++) {
            set("arrow.filled", (SET)GdipSetAdjustableArrowCapFillState, cap, STATES[j], TRUE);
        }
        /* 共通の値を変えてから、矢じりの値を変える。 */
        set("arrow.base", (SET)GdipSetCustomLineCapBaseCap, cap, 1, TRUE);
        set("arrow.inset", GdipSetCustomLineCapBaseInset, cap, 0x40e00000, TRUE);
        set("arrow.scale", GdipSetCustomLineCapWidthScale, cap, 0x40e00000, TRUE);
        set("arrow.join", (SET)GdipSetCustomLineCapStrokeJoin, cap, 2, TRUE);
        refused("arrow.caps", GdipSetCustomLineCapStrokeCaps(cap, 1, 2));
        shown("arrow.caps", cap, TRUE);
        set("arrow.after.filled", (SET)GdipSetAdjustableArrowCapFillState, cap, STATES[i], TRUE);
        set("arrow.after.base", (SET)GdipSetCustomLineCapBaseCap, cap, 1, TRUE);
        set("arrow.after.inset", GdipSetCustomLineCapBaseInset, cap, 0x40e00000, TRUE);
        set("arrow.after.middle", GdipSetAdjustableArrowCapMiddleInset, cap, ONE, TRUE);
        set("arrow.after.base", (SET)GdipSetCustomLineCapBaseCap, cap, 1, TRUE);
        set("arrow.after.height", GdipSetAdjustableArrowCapHeight, cap, ONE, TRUE);
        set("arrow.after.base", (SET)GdipSetCustomLineCapBaseCap, cap, 1, TRUE);
        set("arrow.after.width", GdipSetAdjustableArrowCapWidth, cap, 0x40400000, TRUE);
        refused("arrow.delete", GdipDeleteCustomLineCap(cap));
    }
}

/* 今と同じ値 (ビットが同じか、数として等しいか) を渡したとき、底を矢じりのものに戻すか。 */
static void same_values(void) {
    static const REAL NOW[5] = {0x40400000, 0, 0x80000000, 0x7fc00000, 0x7f800000};
    static const REAL NEXT[7] = {0x40400000, 0x40400001, 0, 0x80000000, 0x7fc00000, 0x7fc00001, 0x7f800000};
    static const DWORD STATES[4] = {0, 1, 2, 0xffffffff};
    static const SET SETS[4] = {GdipSetAdjustableArrowCapHeight, GdipSetAdjustableArrowCapWidth, GdipSetAdjustableArrowCapMiddleInset, (SET)GdipSetAdjustableArrowCapFillState};
    DWORD which;
    DWORD now;
    DWORD next;
    for (which = 0; which < 4; which++) {
        for (now = 0; now < (which == 3 ? 4u : 5u); now++) {
            for (next = 0; next < (which == 3 ? 4u : 7u); next++) {
                GPOBJ cap = NULL;
                GdipCreateAdjustableArrowCap(0x40a00000, 0x40e00000, TRUE, &cap);
                SETS[which](cap, which == 3 ? STATES[now] : NOW[now]);
                GdipSetCustomLineCapBaseCap(cap, 1);
                GdipSetCustomLineCapBaseInset(cap, 0x41000000);
                say("same ");
                say_dec(which);
                say(" ");
                say_hex(which == 3 ? STATES[now] : NOW[now]);
                say(" ");
                set("to", SETS[which], cap, which == 3 ? STATES[next] : NEXT[next], TRUE);
                GdipDeleteCustomLineCap(cap);
            }
        }
    }
}

/* 写しは元と別の物で、塗りの長さが足りない矢じりは写せない。 */
static void copied(const char *name, GPOBJ cap, BOOL arrow) {
    GPOBJ other = (GPOBJ)UNSET;
    say(name);
    say("=");
    say_status(GdipCloneCustomLineCap(cap, &other));
    if (other == NULL || other == (GPOBJ)UNSET) {
        say(other == NULL ? " null" : " unset");
    } else {
        GdipSetCustomLineCapBaseInset(cap, 0x41000000);
        say_cap(other, arrow);
        GdipDeleteCustomLineCap(other);
    }
    end_line();
}

static void copies(void) {
    static const REAL HEIGHTS[9] = {0, ONE, 0x33ffffff, 0x34000000, 0x34000001, 0xbf800000, 0x7fc00000, 0x7f800000, 0x40400000};
    static const REAL WIDTHS[8] = {0, ONE, 0x33ffffff, 0x34000000, 0x34000001, 0xbf800000, 0x7fc00000, 0x7f800000};
    static const REAL MIDDLES[6] = {0, ONE, 0xbf800000, 0x40400000, 0x3f7ffffe, 0x7fc00000};
    GPOBJ stroke = path_of(SHAPE[0], 3, FALSE);
    GPOBJ cap = NULL;
    DWORD height;
    DWORD width;
    DWORD middle;
    int filled;
    GdipCreateCustomLineCap(NULL, stroke, 2, ONE, &cap);
    GdipSetCustomLineCapStrokeCaps(cap, 1, 2);
    GdipSetCustomLineCapStrokeJoin(cap, 2);
    GdipSetCustomLineCapWidthScale(cap, 0x40000000);
    copied("plain.clone", cap, FALSE);
    shown("plain.after", cap, FALSE);
    GdipDeleteCustomLineCap(cap);
    GdipDeletePath(stroke);
    GdipCreateAdjustableArrowCap(0x40400000, 0x40000000, TRUE, &cap);
    GdipSetCustomLineCapStrokeCaps(cap, 1, 2);
    GdipSetCustomLineCapStrokeJoin(cap, 2);
    GdipSetCustomLineCapWidthScale(cap, 0x40000000);
    GdipSetCustomLineCapBaseCap(cap, 1);
    GdipSetCustomLineCapBaseInset(cap, 0x40e00000);
    copied("arrow.clone.changed", cap, TRUE);
    GdipSetAdjustableArrowCapWidth(cap, 0);
    copied("arrow.clone.refused", cap, TRUE);
    GdipDeleteCustomLineCap(cap);
    for (height = 0; height < 9; height++) {
        for (width = 0; width < 8; width++) {
            for (filled = 0; filled < 2; filled++) {
                say("arrow.clones ");
                say_hex(HEIGHTS[height]);
                say(" ");
                say_hex(WIDTHS[width]);
                say(filled ? " filled=" : " open=");
                for (middle = 0; middle < 6; middle++) {
                    GPOBJ other = NULL;
                    DWORD status;
                    GdipCreateAdjustableArrowCap(HEIGHTS[height], WIDTHS[width], filled, &cap);
                    GdipSetAdjustableArrowCapMiddleInset(cap, MIDDLES[middle]);
                    status = GdipCloneCustomLineCap(cap, &other);
                    say_dec(status);
                    if ((status == 0) != (other != NULL)) {
                        say("?");
                    }
                    GdipDeleteCustomLineCap(other);
                    GdipDeleteCustomLineCap(cap);
                }
                SetLastError(MARK);
                end_line();
            }
        }
    }
}

/* NULL の答え。cap は NULL か、起きているときの矢じり。 */
static void refusals(GPOBJ cap) {
    GPOBJ made = (GPOBJ)UNSET;
    DWORD value = UNSET;
    refused("create.none", GdipCreateCustomLineCap(NULL, NULL, 0, 0, &made));
    refused("create.none_null_out", GdipCreateCustomLineCap(NULL, NULL, 0, 0, NULL));
    refused("arrow.null_out", GdipCreateAdjustableArrowCap(ONE, ONE, TRUE, NULL));
    refused("clone.null", GdipCloneCustomLineCap(NULL, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    refused("delete.null", GdipDeleteCustomLineCap(NULL));
    refused("type.null", GdipGetCustomLineCapType(NULL, (int *)&value));
    refused("base.null", GdipGetCustomLineCapBaseCap(NULL, (int *)&value));
    refused("inset.null", GdipGetCustomLineCapBaseInset(NULL, &value));
    refused("scale.null", GdipGetCustomLineCapWidthScale(NULL, &value));
    refused("join.null", GdipGetCustomLineCapStrokeJoin(NULL, (int *)&value));
    refused("caps.null", GdipGetCustomLineCapStrokeCaps(NULL, (int *)&value, (int *)&value));
    refused("height.null", GdipGetAdjustableArrowCapHeight(NULL, &value));
    refused("width.null", GdipGetAdjustableArrowCapWidth(NULL, &value));
    refused("middle.null", GdipGetAdjustableArrowCapMiddleInset(NULL, &value));
    refused("filled.null", GdipGetAdjustableArrowCapFillState(NULL, (BOOL *)&value));
    refused("value.unset", value == UNSET);
    refused("set.base.null", GdipSetCustomLineCapBaseCap(NULL, 0));
    refused("set.inset.null", GdipSetCustomLineCapBaseInset(NULL, 0));
    refused("set.scale.null", GdipSetCustomLineCapWidthScale(NULL, 0));
    refused("set.join.null", GdipSetCustomLineCapStrokeJoin(NULL, 0));
    refused("set.caps.null", GdipSetCustomLineCapStrokeCaps(NULL, 0, 0));
    refused("set.height.null", GdipSetAdjustableArrowCapHeight(NULL, 0));
    refused("set.width.null", GdipSetAdjustableArrowCapWidth(NULL, 0));
    refused("set.middle.null", GdipSetAdjustableArrowCapMiddleInset(NULL, 0));
    refused("set.filled.null", GdipSetAdjustableArrowCapFillState(NULL, 0));
    if (cap != NULL) {
        refused("type.null_out", GdipGetCustomLineCapType(cap, NULL));
        refused("base.null_out", GdipGetCustomLineCapBaseCap(cap, NULL));
        refused("inset.null_out", GdipGetCustomLineCapBaseInset(cap, NULL));
        refused("scale.null_out", GdipGetCustomLineCapWidthScale(cap, NULL));
        refused("join.null_out", GdipGetCustomLineCapStrokeJoin(cap, NULL));
        refused("caps.null_start", GdipGetCustomLineCapStrokeCaps(cap, NULL, (int *)&value));
        refused("caps.null_end", GdipGetCustomLineCapStrokeCaps(cap, (int *)&value, NULL));
        refused("value.unset", value == UNSET);
        refused("height.null_out", GdipGetAdjustableArrowCapHeight(cap, NULL));
        refused("width.null_out", GdipGetAdjustableArrowCapWidth(cap, NULL));
        refused("middle.null_out", GdipGetAdjustableArrowCapMiddleInset(cap, NULL));
        refused("filled.null_out", GdipGetAdjustableArrowCapFillState(cap, NULL));
    }
}

static void stopped(const char *when) {
    GPOBJ made = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("arrow", GdipCreateAdjustableArrowCap(ONE, ONE, TRUE, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    refusals(NULL);
}

void entry(void) {
    DWORD token;
    GPOBJ cap = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipcap: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    from_paths();
    random_fills();
    bases();
    arrows();
    same_values();
    copies();
    say("refusals\r\n");
    GdipCreateAdjustableArrowCap(ONE, ONE, TRUE, &cap);
    refusals(cap);
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdipcap: end\r\n");
    gp_flush();
    ExitProcess(42);
}
