/*
 * msvcrt.dll の memcpy_s・memmove_s・strerror_s・_wcserror・_wcserror_s。
 *
 * 行は `札=答え印:入れ物` の並び (印と入れ物の形は safecall.h)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 48
#include "safecall.h"

typedef unsigned short WCHAR;

IMPORT int memcpy_s(void *to, size_t size, const void *from, size_t count);
IMPORT int memmove_s(void *to, size_t size, const void *from, size_t count);
IMPORT int strerror_s(char *text, size_t size, int number);
IMPORT WCHAR *_wcserror(int number);
IMPORT int _wcserror_s(WCHAR *text, size_t size, int number);

static WCHAR wide[ROOM];

static char *fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = '~';
        wide[at] = '~';
    }
    return buffer;
}

static WCHAR *fresh_wide(void) {
    fresh();
    return wide;
}

/* 広い字の入れ物を、書くために写す。 */
static int narrowed(int answer) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = (char)wide[at];
    }
    return answered(answer);
}
/* `札.<大きさ>.<数>`。 */
static void grid(const char *label, int(__cdecl *call)(void *, size_t, const void *, size_t)) {
    DWORD size, count;
    for (size = 0; size < 6; size++) {
        for (count = 0; count < 7; count++) {
            int answer;
            fresh();
            begin();
            answer = call(buffer, size, "abcdefgh", count);
            add_text(label);
            add('.');
            add_number(size);
            add('.');
            add_number(count);
            add('=');
            add_number((DWORD)answer);
            add_marks();
            add(':');
            add_units(buffer, 8);
            finish();
        }
    }
}

/* 重なる写し。 */
static void overlaps(void) {
    DWORD to, from;
    for (to = 0; to < 4; to++) {
        for (from = 0; from < 4; from++) {
            DWORD at;
            fresh();
            for (at = 0; at < 8; at++) {
                buffer[at] = (char)('a' + at);
            }
            begin();
            memmove_s(buffer + to, 5, buffer + from, 4);
            add_text("overlap.");
            add_number(to);
            add('.');
            add_number(from);
            add('=');
            add_units(buffer, 8);
            add_marks();
            finish();
        }
    }
}

/* エラーの文。`error.<番号>.<大きさ>`。 */
static void errors(void) {
    static const int NUMBERS[12] = {-2147483647 - 1, -1, 0, 1, 2, 22, 34, 42, 43, 44, 99, 1000};
    static const DWORD SIZES[7] = {0, 1, 2, 5, 13, 14, ROOM};
    DWORD number, size;
    for (number = 0; number < 12; number++) {
        for (size = 0; size < 7; size++) {
            int answer;
            fresh();
            begin();
            answer = strerror_s(buffer, SIZES[size], NUMBERS[number]);
            add_text("error.");
            add_number((DWORD)NUMBERS[number]);
            add('.');
            add_number(SIZES[size]);
            add('=');
            add_number((DWORD)answer);
            add_marks();
            add(':');
            add_units(buffer, ROOM);
            begin();
            answer = _wcserror_s(fresh_wide(), SIZES[size], NUMBERS[number]);
            add(' ');
            add_number((DWORD)answer);
            add_marks();
            add(':');
            narrowed(0);
            finish();
        }
    }
}

/* `werror.<番号>=<文>` 0 から 44 と、範囲の外。 */
static void wide_errors(void) {
    int number;
    for (number = -1; number < 45; number++) {
        const WCHAR *text;
        begin();
        text = _wcserror(number);
        add_text("werror.");
        add_number((DWORD)number);
        add('=');
        while (*text != 0) {
            add((char)*text++);
        }
        add_marks();
        finish();
    }
}

ROW(memcpy_to, memcpy_s(NULL, 4, "abc", 2))
ROW(memcpy_to_zero, memcpy_s(NULL, 0, "abc", 0))
ROW(memcpy_to_none, memcpy_s(NULL, 4, "abc", 0))
ROW(memcpy_from, answered(memcpy_s(fresh(), 4, NULL, 2)))
ROW(memcpy_from_none, answered(memcpy_s(fresh(), 4, NULL, 0)))
ROW(memcpy_from_more, answered(memcpy_s(fresh(), 4, NULL, 5)))
ROW(memmove_to, memmove_s(NULL, 4, "abc", 2))
ROW(memmove_from, answered(memmove_s(fresh(), 4, NULL, 2)))
ROW(memmove_from_none, answered(memmove_s(fresh(), 4, NULL, 0)))
ROW(error_null, strerror_s(NULL, 4, 2))
ROW(error_null_zero, strerror_s(NULL, 0, 2))
ROW(werror_null, _wcserror_s(NULL, 4, 2))

static const Case CASES[] = {
    NAMED(memcpy_to), NAMED(memcpy_to_zero), NAMED(memcpy_to_none), NAMED(memcpy_from), NAMED(memcpy_from_none), NAMED(memcpy_from_more),
    NAMED(memmove_to), NAMED(memmove_from), NAMED(memmove_from_none), NAMED(error_null), NAMED(error_null_zero), NAMED(werror_null),
};

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtsafemem: start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    grid("copy", memcpy_s);
    grid("move", memmove_s);
    overlaps();
    errors();
    wide_errors();
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put("crtsafemem: end\r\n");
    ExitProcess(42);
}
