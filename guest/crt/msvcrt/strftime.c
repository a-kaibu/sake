#include "internal.h"

/* ---- 時刻の文字列 (strftime・wcsftime) ----------------------------------------------------- */

IMPORT int WINAPI WideCharToMultiByte(unsigned int page, DWORD flags, const WCHAR *wide, int units, char *bytes, int room,
                                      const char *substitute, int *substituted);

/* "C" ロケールの曜日と月の名前。略した名前は初めの三字。 */
static const char *const DAY_NAMES[7] = {"Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"};
static const char *const MONTH_NAMES[12] = {"January", "February", "March",     "April",   "May",      "June",
                                            "July",    "August",   "September", "October", "November", "December"};

/* 書き出し先。units は WCHAR の列なら 1。room は終わりの 0 を含む入れ物の字の数で、入らなくなれば used は room のまま。 */
typedef struct {
    void *to;
    size_t room;
    size_t used;
    int wide;
} Written;

static void emit(Written *out, unsigned int unit) {
    if (out->used >= out->room) {
        return;
    }
    if (out->wide) {
        ((WCHAR *)out->to)[out->used] = (WCHAR)unit;
    } else {
        ((char *)out->to)[out->used] = (char)unit;
    }
    out->used++;
}

static void emit_text(Written *out, const char *text, int limit) {
    while (*text != 0 && limit-- > 0) {
        emit(out, (unsigned char)*text++);
    }
}

/* value (0 以上) を width 桁の 0 詰めで書く。plain ('#') なら詰めない。 */
static void emit_number(Written *out, int value, int width, int plain) {
    char digits[12];
    int count = 0;
    do {
        digits[count++] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    while (!plain && count < width) {
        digits[count++] = '0';
    }
    while (count > 0) {
        emit(out, (unsigned char)digits[--count]);
    }
}

/* 日付と時刻をまとめた字 (c・x) の数は、欄を検めずに下の width 桁を書く (msvcrt の _store_num)。負の数は '0' より
 * 前の字になる。 */
static void emit_digits(Written *out, int value, int width) {
    char digits[4];
    int count;
    for (count = 0; count < width; count++) {
        digits[count] = (char)('0' + value % 10);
        value /= 10;
    }
    while (count > 0) {
        emit(out, (unsigned char)digits[--count]);
    }
}

/* 時間帯の名前 (夏時間の欄が 0 でなければ夏時間の名前)。広い字の形は入れ物に入る所まで書き、狭い字の形と違って
 * 失敗にしない。 */
static void emit_zone(Written *out, int daylight) {
    TIME_ZONE_INFORMATION zone;
    const WCHAR *name;
    char bytes[64];
    int count;
    if (getenv("TZ") != NULL) {
        CrtUnsupported("strftime", "環境変数 TZ の時間帯");
        return;
    }
    GetTimeZoneInformation(&zone);
    name = daylight != 0 ? zone.daylight_name : zone.standard_name;
    if (out->wide) {
        while (*name != 0 && out->used + 1 < out->room) {
            emit(out, *name++);
        }
        return;
    }
    count = WideCharToMultiByte(0, 0, name, -1, bytes, sizeof(bytes), NULL, NULL);
    if (count > 0) {
        emit_text(out, bytes, count);
    }
}

#define WITHIN(value, low, high) ((value) >= (low) && (value) <= (high))

/* 書式の一字 letter を書く。plain は '#' の有無。知らない字か、要る欄が範囲の外なら 0。
 * tm は msvcrt の struct tm の欄の順 (秒・分・時・日・月・年・曜日・年の中の日・夏時間)。 */
static int emit_field(Written *out, unsigned int letter, int plain, const int *tm) {
    switch (letter) {
    case 'a':
    case 'A':
        if (!WITHIN(tm[6], 0, 6)) {
            return 0;
        }
        emit_text(out, DAY_NAMES[tm[6]], letter == 'a' ? 3 : 9);
        return 1;
    case 'b':
    case 'B':
        if (!WITHIN(tm[4], 0, 11)) {
            return 0;
        }
        emit_text(out, MONTH_NAMES[tm[4]], letter == 'b' ? 3 : 9);
        return 1;
    case 'c':
        if (!emit_field(out, 'x', plain, tm)) {
            return 0;
        }
        emit(out, ' ');
        return emit_field(out, 'X', plain, tm);
    case 'd':
        if (!WITHIN(tm[3], 1, 31)) {
            return 0;
        }
        emit_number(out, tm[3], 2, plain);
        return 1;
    case 'H':
    case 'I':
        if (!WITHIN(tm[2], 0, 23)) {
            return 0;
        }
        emit_number(out, letter == 'H' ? tm[2] : (tm[2] + 11) % 12 + 1, 2, plain);
        return 1;
    case 'j':
        if (!WITHIN(tm[7], 0, 365)) {
            return 0;
        }
        emit_number(out, tm[7] + 1, 3, plain);
        return 1;
    case 'm':
        if (!WITHIN(tm[4], 0, 11)) {
            return 0;
        }
        emit_number(out, tm[4] + 1, 2, plain);
        return 1;
    case 'M':
        if (!WITHIN(tm[1], 0, 59)) {
            return 0;
        }
        emit_number(out, tm[1], 2, plain);
        return 1;
    case 'p':
        if (!WITHIN(tm[2], 0, 23)) {
            return 0;
        }
        emit_text(out, tm[2] < 12 ? "AM" : "PM", 2);
        return 1;
    case 'S':
        if (!WITHIN(tm[0], 0, 59)) {
            return 0;
        }
        emit_number(out, tm[0], 2, plain);
        return 1;
    case 'U':
    case 'W':
        if (!WITHIN(tm[6], 0, 6) || !WITHIN(tm[7], 0, 365)) {
            return 0;
        }
        emit_number(out, (tm[7] + 7 - (letter == 'U' ? tm[6] : (tm[6] + 6) % 7)) / 7, 2, plain);
        return 1;
    case 'w':
        if (!WITHIN(tm[6], 0, 6)) {
            return 0;
        }
        emit_number(out, tm[6], 1, plain);
        return 1;
    case 'x':
        /* 短い日付は MM/dd/yy、'#' は長い日付 dddd, MMMM dd, yyyy。どちらも数は 0 詰めのままで、年を検めるのは長い日付だけ。 */
        if (!WITHIN(tm[3], 1, 31) || !WITHIN(tm[4], 0, 11) || (plain && (!WITHIN(tm[5], -1900, 8099) || !WITHIN(tm[6], 0, 6)))) {
            return 0;
        }
        if (plain) {
            emit_text(out, DAY_NAMES[tm[6]], 9);
            emit_text(out, ", ", 2);
            emit_text(out, MONTH_NAMES[tm[4]], 9);
            emit(out, ' ');
            emit_digits(out, tm[3], 2);
            emit_text(out, ", ", 2);
            emit_digits(out, tm[5] + 1900, 4);
            return 1;
        }
        emit_digits(out, tm[4] + 1, 2);
        emit(out, '/');
        emit_digits(out, tm[3], 2);
        emit(out, '/');
        emit_digits(out, (tm[5] + 1900) % 100, 2);
        return 1;
    case 'X':
        if (!WITHIN(tm[2], 0, 23) || !WITHIN(tm[1], 0, 59) || !WITHIN(tm[0], 0, 59)) {
            return 0;
        }
        emit_digits(out, tm[2], 2);
        emit(out, ':');
        emit_digits(out, tm[1], 2);
        emit(out, ':');
        emit_digits(out, tm[0], 2);
        return 1;
    case 'y':
    case 'Y':
        if (!WITHIN(tm[5], -1900, 8099)) {
            return 0;
        }
        if (letter == 'y') {
            emit_number(out, (tm[5] + 1900) % 100, 2, plain);
        } else {
            emit_number(out, tm[5] + 1900, 4, plain);
        }
        return 1;
    case 'z':
    case 'Z':
        emit_zone(out, tm[8]);
        return 1;
    case '%':
        emit(out, '%');
        return 1;
    default:
        return 0;
    }
}

static unsigned int unit_at(const void *format, size_t at, int wide) {
    return wide ? ((const WCHAR *)format)[at] : ((const unsigned char *)format)[at];
}

/* 書いた字の数 (終わりの 0 を除く)。引数や書式や欄の誤りは 0 と EINVAL、入らなければ 0 と ERANGE で、どちらも
 * 入れ物があれば空にする。 */
static size_t formatted_time(void *to, size_t room, const void *format, const int *tm, int wide) {
    Written out = {to, room, 0, wide};
    size_t at = 0;
    unsigned int unit;
    int valid = to != NULL && room != 0 && format != NULL && tm != NULL;
    while (valid && out.used < room && (unit = unit_at(format, at++, wide)) != 0) {
        int plain = 0;
        if (unit != '%') {
            emit(&out, unit);
            continue;
        }
        unit = unit_at(format, at++, wide);
        if (unit == '#') {
            plain = 1;
            unit = unit_at(format, at++, wide);
        }
        valid = emit_field(&out, unit, plain, tm);
    }
    if (valid && out.used < room) {
        emit(&out, 0);
        return out.used - 1;
    }
    if (to != NULL && room != 0) {
        out.used = 0;
        emit(&out, 0);
    }
    if (valid) {
        set_errno(ERANGE);
    } else {
        invalid_parameter();
    }
    return 0;
}

size_t strftime(char *to, size_t room, const char *format, const int *tm) {
    return formatted_time(to, room, format, tm, 0);
}

size_t wcsftime(WCHAR *to, size_t room, const WCHAR *format, const int *tm) {
    return formatted_time(to, room, format, tm, 1);
}
