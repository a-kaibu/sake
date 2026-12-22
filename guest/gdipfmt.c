/*
 * GDI+ の文字の並べ方 (GpStringFormat) の格子。
 *
 * 作る・写す・消す関数と、六つの番号・タブの位置・数字の置き換え・測る文字の範囲を読み書きする関数を、番号の境と並びの長さの格子に通す。
 * 共有の二つの並べ方 (GenericDefault と GenericTypographic) の値と、変えた後・消した後・始め直した後の値も書く。
 */
#include "gdiplus.h"

typedef unsigned short WORD;

typedef struct {
    int first;
    int length;
} RANGE;

IMPORT DWORD WINAPI GdipCreateStringFormat(int flags, WORD language, GPOBJ *made);
IMPORT DWORD WINAPI GdipStringFormatGetGenericDefault(GPOBJ *made);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneStringFormat(GPOBJ format, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteStringFormat(GPOBJ format);
IMPORT DWORD WINAPI GdipSetStringFormatFlags(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatFlags(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatAlign(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatAlign(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatLineAlign(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatLineAlign(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatHotkeyPrefix(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatHotkeyPrefix(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatTrimming(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatTrimming(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatTabStops(GPOBJ format, REAL first, int count, const REAL *stops);
IMPORT DWORD WINAPI GdipGetStringFormatTabStops(GPOBJ format, int count, REAL *first, REAL *stops);
IMPORT DWORD WINAPI GdipGetStringFormatTabStopCount(GPOBJ format, DWORD *count);
IMPORT DWORD WINAPI GdipSetStringFormatDigitSubstitution(GPOBJ format, WORD language, DWORD substitute);
IMPORT DWORD WINAPI GdipGetStringFormatDigitSubstitution(GPOBJ format, WORD *language, DWORD *substitute);
IMPORT DWORD WINAPI GdipSetStringFormatMeasurableCharacterRanges(GPOBJ format, int count, const RANGE *ranges);
IMPORT DWORD WINAPI GdipGetStringFormatMeasurableCharacterRangeCount(GPOBJ format, DWORD *count);

typedef DWORD(WINAPI *GET)(GPOBJ format, DWORD *value);
typedef DWORD(WINAPI *SET)(GPOBJ format, DWORD value);

typedef struct {
    const char *name;
    SET set;
    GET get;
} FIELD;

#define FIELDS 5
#define COUNTS 2
static const FIELD FIELD_LIST[FIELDS + COUNTS] = {
    {"flags", GdipSetStringFormatFlags, GdipGetStringFormatFlags},
    {"align", GdipSetStringFormatAlign, GdipGetStringFormatAlign},
    {"line", GdipSetStringFormatLineAlign, GdipGetStringFormatLineAlign},
    {"hotkey", GdipSetStringFormatHotkeyPrefix, GdipGetStringFormatHotkeyPrefix},
    {"trim", GdipSetStringFormatTrimming, GdipGetStringFormatTrimming},
    {"tabs", NULL, GdipGetStringFormatTabStopCount},
    {"ranges", NULL, GdipGetStringFormatMeasurableCharacterRangeCount},
};

static const REAL STOPS[6] = {0x41200000, 0x40a00000, 0x7fc00001, 0x00000001, 0x7f800000, 0x42c80000};

#define ROOM 40
static void clear(DWORD *words) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        words[i] = UNSET;
    }
}

/* タブの位置を `room` 個の出力先へ読んだ答え。 */
static void say_stops(GPOBJ format, int room) {
    DWORD stops[ROOM];
    REAL first = UNSET;
    clear(stops);
    say_status(GdipGetStringFormatTabStops(format, room, &first, stops));
    say_words(&first, 1);
    say_words(stops, room < 0 ? 1 : (DWORD)room + 1);
}

/* 全ての値。 */
static void show(const char *name, GPOBJ format) {
    DWORD i;
    DWORD count = 0;
    WORD language[2] = {0xcccc, 0xcccc};
    DWORD substitute = UNSET;
    say(name);
    say("=");
    for (i = 0; i < FIELDS + COUNTS; i++) {
        DWORD value = UNSET;
        say(" ");
        say(FIELD_LIST[i].name);
        say(":");
        say_status(FIELD_LIST[i].get(format, &value));
        say_words(&value, 1);
        if (i == FIELDS) {
            count = value;
        }
    }
    say(" digits:");
    say_status(GdipGetStringFormatDigitSubstitution(format, language, &substitute));
    say(" ");
    say_hex(((DWORD)language[1] << 16) | language[0]);
    say_words(&substitute, 1);
    say(" stops:");
    say_stops(format, count < ROOM ? (int)count : 0);
    end_line();
}

static void numbers(void) {
    static const DWORD VALUES[22] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 0x10, 0x20, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x7fff, 0x8000, 0x10000, 0x7fffffff, 0x80000000, 0xffffffff};
    static const WORD LANGUAGES[8] = {0, 0x400, 0x800, 0x409, 0x411, 0x7f, 0x1000, 0xffff};
    DWORD i;
    DWORD k;
    for (i = 0; i < 22; i++) {
        GPOBJ format = NULL;
        say("make ");
        say_hex(VALUES[i]);
        say(" ");
        say_hex(LANGUAGES[i % 8]);
        say("=");
        say_status(GdipCreateStringFormat((int)VALUES[i], LANGUAGES[i % 8], &format));
        end_line();
        show("made", format);
        for (k = 0; k < FIELDS; k++) {
            say("set.");
            say(FIELD_LIST[k].name);
            say(" ");
            say_hex(VALUES[i]);
            say("=");
            say_status(FIELD_LIST[k].set(format, 1));
            say(" ");
            say_status(FIELD_LIST[k].set(format, VALUES[i]));
            end_line();
        }
        show("set", format);
        GdipDeleteStringFormat(format);
    }
}

static void digits(GPOBJ format) {
    static const WORD LANGUAGES[4] = {0, 0x401, 0x411, 0xffff};
    static const DWORD VALUES[9] = {0, 1, 2, 3, 4, 5, 0x100, 0x80000000, 0xffffffff};
    DWORD i;
    for (i = 0; i < 9 * 4; i++) {
        WORD language[2] = {0xcccc, 0xcccc};
        DWORD substitute = UNSET;
        say("digits ");
        say_hex(LANGUAGES[i % 4]);
        say(" ");
        say_hex(VALUES[i / 4]);
        say("=");
        say_status(GdipSetStringFormatDigitSubstitution(format, LANGUAGES[i % 4], VALUES[i / 4]));
        say(" ");
        say_status(GdipGetStringFormatDigitSubstitution(format, language, &substitute));
        say(" ");
        say_hex(language[0]);
        say_words(&substitute, 1);
        end_line();
    }
}

/* タブの位置を渡した答えと、その後の値。 */
static void set_tabs(GPOBJ format, REAL first, int count, const REAL *stops) {
    say("tabs ");
    say_hex(first);
    say(" ");
    say_hex((DWORD)count);
    say_words(stops, count < 0 ? 0 : (DWORD)count);
    say("=");
    say_status(GdipSetStringFormatTabStops(format, first, count, stops));
    end_line();
    show("tabs.set", format);
}

static void tabs(GPOBJ format) {
    static const int COUNTS_ASKED[8] = {3, 1, 0, 6, 2, -1, -2147483647 - 1, 0};
    static const REAL ONE_STOP[10] = {0x41200000, 0xc0a00000, 0x7fc00001, 0xffc00001, 0x80000000, 0x80000001, 0x00000001, 0x7f800000, 0xff800000, 0x42c80000};
    static const REAL WITH_LOW[4] = {0x41200000, 0x41a00000, 0xbf800000, 0x41f00000};
    DWORD i;
    int room;
    for (i = 0; i < 8; i++) {
        set_tabs(format, 0x40000000 + (i << 20), COUNTS_ASKED[i], STOPS);
        for (room = 0; room < 8; room++) {
            say("tabs.room ");
            say_hex((DWORD)room);
            say("=");
            say_stops(format, room);
            end_line();
        }
    }
    /* どの位置と始めの幅が拒まれるか。 */
    for (i = 0; i < 10; i++) {
        set_tabs(format, 0, 1, ONE_STOP + i);
        set_tabs(format, ONE_STOP[i], 1, STOPS);
        set_tabs(format, ONE_STOP[i], 0, STOPS);
    }
    set_tabs(format, ONE, 2, WITH_LOW);
    set_tabs(format, ONE, 3, WITH_LOW);
    set_tabs(format, ONE, 4, WITH_LOW);
}

static void ranges(GPOBJ format) {
    static const int COUNTS_ASKED[12] = {3, 0, 1, 32, 33, 31, -1, 2, -2147483647 - 1, 1000, 1, 0};
    static const RANGE ODD[6] = {{0, 0}, {-1, 1}, {1, -1}, {5, -5}, {2147483647, 2147483647}, {-2147483647 - 1, 0}};
    static RANGE list[1000];
    DWORD i;
    for (i = 0; i < 1000; i++) {
        list[i].first = (int)i;
        list[i].length = 2;
    }
    for (i = 0; i < 12; i++) {
        DWORD count = UNSET;
        say("ranges ");
        say_hex((DWORD)COUNTS_ASKED[i]);
        say("=");
        say_status(GdipSetStringFormatMeasurableCharacterRanges(format, COUNTS_ASKED[i], list));
        GdipGetStringFormatMeasurableCharacterRangeCount(format, &count);
        say_words(&count, 1);
        end_line();
    }
    for (i = 0; i < 6; i++) {
        DWORD count = UNSET;
        GdipSetStringFormatMeasurableCharacterRanges(format, 0, list);
        say("range ");
        say_hex((DWORD)ODD[i].first);
        say(" ");
        say_hex((DWORD)ODD[i].length);
        say("=");
        say_status(GdipSetStringFormatMeasurableCharacterRanges(format, 1, ODD + i));
        say(" ");
        say_status(GdipGetStringFormatMeasurableCharacterRangeCount(format, &count));
        say_words(&count, 1);
        end_line();
    }
}

/* 写しは元と別の並べ方で、全ての値を持つ。 */
static void copies(void) {
    static const RANGE RANGES[2] = {{0, 1}, {2, 3}};
    GPOBJ format = NULL;
    GPOBJ other = NULL;
    GdipCreateStringFormat(0x6004, 0x411, &format);
    GdipSetStringFormatAlign(format, 1);
    GdipSetStringFormatLineAlign(format, 2);
    GdipSetStringFormatHotkeyPrefix(format, 1);
    GdipSetStringFormatTrimming(format, 5);
    GdipSetStringFormatTabStops(format, ONE, 2, STOPS);
    GdipSetStringFormatDigitSubstitution(format, 0x401, 2);
    GdipSetStringFormatMeasurableCharacterRanges(format, 2, RANGES);
    show("copy.from", format);
    refused("copy", GdipCloneStringFormat(format, &other));
    GdipSetStringFormatFlags(format, 0);
    GdipSetStringFormatTabStops(format, 0, 1, STOPS + 5);
    GdipSetStringFormatMeasurableCharacterRanges(format, 0, RANGES);
    show("copy.changed", format);
    refused("copy.delete", GdipDeleteStringFormat(format));
    show("copy.other", other);
    GdipDeleteStringFormat(other);
}

/* 共有の並べ方。`change` なら変えて、消してから、もう一度もらう。 */
static void shared(int change) {
    GPOBJ usual = (GPOBJ)UNSET;
    GPOBJ again = (GPOBJ)UNSET;
    GPOBJ typographic = (GPOBJ)UNSET;
    GPOBJ copy = NULL;
    refused("generic", GdipStringFormatGetGenericDefault(&usual));
    refused("generic.again", GdipStringFormatGetGenericDefault(&again));
    refused("generic.same", usual == again);
    refused("typographic", GdipStringFormatGetGenericTypographic(&typographic));
    refused("typographic.again", GdipStringFormatGetGenericTypographic(&again));
    refused("typographic.same", typographic == again);
    refused("typographic.other", typographic == usual);
    show("generic", usual);
    show("typographic", typographic);
    if (!change) {
        return;
    }
    refused("generic.copy", GdipCloneStringFormat(usual, &copy));
    refused("generic.copy.same", copy == usual);
    refused("generic.set", GdipSetStringFormatAlign(usual, 2));
    refused("generic.tabs", GdipSetStringFormatTabStops(usual, ONE, 2, STOPS));
    refused("typographic.set", GdipSetStringFormatFlags(typographic, 0x1000));
    show("generic.copy", copy);
    GdipDeleteStringFormat(copy);
    shared(0);
    refused("generic.delete", GdipDeleteStringFormat(usual));
    refused("typographic.delete", GdipDeleteStringFormat(typographic));
    shared(0);
}

/* NULL の答え。format は NULL か、起きているときの並べ方。 */
static void refusals(GPOBJ format) {
    static const RANGE RANGES[1] = {{0, 1}};
    GPOBJ made = (GPOBJ)UNSET;
    DWORD value = UNSET;
    DWORD other = UNSET;
    DWORD i;
    for (i = 0; i < FIELDS + COUNTS; i++) {
        if (format != NULL) {
            say(FIELD_LIST[i].name);
            say(".");
            refused("null_out", FIELD_LIST[i].get(format, NULL));
        }
        say(FIELD_LIST[i].name);
        say(".");
        refused("nulls", FIELD_LIST[i].get(NULL, NULL));
    }
    refused("hotkey.set_null_wrong", GdipSetStringFormatHotkeyPrefix(NULL, 3));
    refused("trim.set_null_wrong", GdipSetStringFormatTrimming(NULL, 6));
    refused("ranges.null", GdipGetStringFormatMeasurableCharacterRangeCount(NULL, &value));
    refused("make.null_out", GdipCreateStringFormat(0, 0, NULL));
    refused("generic.null_out", GdipStringFormatGetGenericDefault(NULL));
    refused("typographic.null_out", GdipStringFormatGetGenericTypographic(NULL));
    refused("clone.nulls", GdipCloneStringFormat(NULL, NULL));
    refused("clone.unset", made == (GPOBJ)UNSET);
    refused("delete.null", GdipDeleteStringFormat(NULL));
    refused("tabs.set_nulls", GdipSetStringFormatTabStops(NULL, 0, 1, NULL));
    refused("tabs.get_null_first", GdipGetStringFormatTabStops(NULL, 1, NULL, &other));
    refused("tabs.get_null_out", GdipGetStringFormatTabStops(NULL, 1, &value, NULL));
    refused("ranges.set_null", GdipSetStringFormatMeasurableCharacterRanges(NULL, 1, RANGES));
    refused("value.unset", value == UNSET && other == UNSET);
    if (format != NULL) {
        refused("clone.null_out", GdipCloneStringFormat(format, NULL));
        refused("tabs.set", GdipSetStringFormatTabStops(format, ONE, 2, STOPS));
        refused("tabs.null_stops", GdipSetStringFormatTabStops(format, 0, 1, NULL));
        refused("tabs.null_stops_none", GdipSetStringFormatTabStops(format, 0, 0, NULL));
        refused("tabs.null_stops_few", GdipSetStringFormatTabStops(format, 0, -1, NULL));
        show("tabs.null_stops.after", format);
        refused("tabs.set", GdipSetStringFormatTabStops(format, ONE, 2, STOPS));
        refused("tabs.null_first", GdipGetStringFormatTabStops(format, 2, NULL, &other));
        refused("tabs.null_out", GdipGetStringFormatTabStops(format, 2, &value, NULL));
        refused("tabs.null_out_none", GdipGetStringFormatTabStops(format, 0, &value, NULL));
        refused("value.unset", value == UNSET && other == UNSET);
        refused("ranges.set", GdipSetStringFormatMeasurableCharacterRanges(format, 1, RANGES));
        refused("ranges.null_list", GdipSetStringFormatMeasurableCharacterRanges(format, 1, NULL));
        refused("ranges.null_list_none", GdipSetStringFormatMeasurableCharacterRanges(format, 0, NULL));
        refused("ranges.null_list_few", GdipSetStringFormatMeasurableCharacterRanges(format, -1, NULL));
        refused("ranges.null_list_many", GdipSetStringFormatMeasurableCharacterRanges(format, 33, NULL));
        show("ranges.null_list.after", format);
        value = UNSET;
        other = UNSET;
        refused("digits.null_language", GdipGetStringFormatDigitSubstitution(format, NULL, &other));
        refused("digits.null_substitute", GdipGetStringFormatDigitSubstitution(format, (WORD *)&value, NULL));
        refused("digits.nulls", GdipGetStringFormatDigitSubstitution(format, NULL, NULL));
        say("digits.values");
        say_words(&value, 1);
        say_words(&other, 1);
        end_line();
    }
}

static void stopped(const char *when) {
    GPOBJ made = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("make", GdipCreateStringFormat(0, 0, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    refusals(NULL);
}

void entry(void) {
    DWORD token;
    GPOBJ format = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipfmt: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    numbers();
    GdipCreateStringFormat(0, 0, &format);
    digits(format);
    tabs(format);
    ranges(format);
    copies();
    shared(1);
    say("refusals\r\n");
    refusals(format);
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    /* 始め直すと、共有の並べ方は元に戻るか。 */
    token = gp_start();
    say("again\r\n");
    shared(0);
    GdiplusShutdown(token);
    say("gdipfmt: end\r\n");
    gp_flush();
    ExitProcess(42);
}
