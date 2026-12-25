/*
 * msvcrt.dll の多バイトと 16 ビットの文字の変換 (mbtowc・mbstowcs・_mbstowcs_l・wctomb・wcstombs・_wcstombs_l)。"C" のロケール。
 *
 * 一行は `札[書かれた単位]=答え 最後のエラー errno N` (errno は変わった時だけ)。入れ物は前に `~` で埋め、8 単位を書く。
 * 札の m は多バイトから、w は 16 ビットから。null は NULL の入れ物か元。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

typedef unsigned short WCHAR;
IMPORT int mbtowc(WCHAR *to, const char *from, size_t size);
IMPORT size_t mbstowcs(WCHAR *to, const char *from, size_t size);
IMPORT size_t _mbstowcs_l(WCHAR *to, const char *from, size_t size, void *locale);
IMPORT int wctomb(char *to, WCHAR unit);
IMPORT size_t wcstombs(char *to, const WCHAR *from, size_t size);
IMPORT size_t _wcstombs_l(char *to, const WCHAR *from, size_t size, void *locale);

#define ROOM 8

static WCHAR wide[ROOM];
static char narrow[ROOM];

static void fill(void) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        wide[i] = '~';
        narrow[i] = '~';
    }
}

static DWORD wides(DWORD got) {
    DWORD i;
    add('[');
    for (i = 0; i < ROOM; i++) {
        if (wide[i] > ' ' && wide[i] < 0x7F) {
            add((char)wide[i]);
        } else {
            add('{');
            add_number(wide[i]);
            add('}');
        }
    }
    add(']');
    return got;
}

static DWORD narrows(DWORD got) {
    DWORD i;
    add('[');
    for (i = 0; i < ROOM; i++) {
        unsigned char unit = (unsigned char)narrow[i];
        if (unit > ' ' && unit < 0x7F) {
            add((char)unit);
        } else {
            add('{');
            add_number(unit);
            add('}');
        }
    }
    add(']');
    return got;
}

#define M(name, call) ROW(name, (fill(), wides((DWORD)(call))))
#define W(name, call) ROW(name, (fill(), narrows((DWORD)(call))))

static const WCHAR abc[] = {'a', 'b', 'c', 0};
static const WCHAR high[] = {'a', 0x80, 0xFF, 'b', 0};
static const WCHAR over[] = {'a', 'b', 0x100, 'c', 0};
static const WCHAR first_over[] = {0x3042, 0};
static const WCHAR empty[] = {0};
static const WCHAR long_text[] = {'0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 0};

M(m_one, mbtowc(wide, "xy", 2))
M(m_one_zero_size, mbtowc(wide, "xy", 0))
M(m_one_high, mbtowc(wide, "\x80", 1))
M(m_one_ff, mbtowc(wide, "\xFF", 4))
M(m_one_nul, mbtowc(wide, "", 1))
M(m_one_nul_zero, mbtowc(wide, "", 0))
M(m_one_null_to, mbtowc(NULL, "xy", 2))
M(m_one_null_from, mbtowc(wide, NULL, 2))
M(m_one_null_both, mbtowc(NULL, NULL, 0))
M(m_all, mbstowcs(wide, "abc", ROOM))
M(m_all_exact, mbstowcs(wide, "abc", 3))
M(m_all_short, mbstowcs(wide, "abc", 2))
M(m_all_zero, mbstowcs(wide, "abc", 0))
M(m_all_high, mbstowcs(wide, "a\x80\xFF" "b", ROOM))
M(m_all_empty, mbstowcs(wide, "", ROOM))
M(m_all_long, mbstowcs(wide, "0123456789", ROOM))
M(m_count, mbstowcs(NULL, "0123456789", 0))
M(m_count_small, mbstowcs(NULL, "0123456789", 3))
M(m_null_from, mbstowcs(wide, NULL, ROOM))
M(m_null_from_count, mbstowcs(NULL, NULL, 0))
M(m_null_from_zero, mbstowcs(wide, NULL, 0))
M(m_huge, mbstowcs(wide, "abc", 0xFFFFFFFFu))
M(ml_all, _mbstowcs_l(wide, "abc", ROOM, NULL))
M(ml_short, _mbstowcs_l(wide, "abc", 2, NULL))
M(ml_count, _mbstowcs_l(NULL, "a\x80", 0, NULL))
M(ml_null_from, _mbstowcs_l(wide, NULL, ROOM, NULL))
W(w_one, wctomb(narrow, 'x'))
W(w_one_high, wctomb(narrow, 0xFF))
W(w_one_over, wctomb(narrow, 0x100))
W(w_one_nul, wctomb(narrow, 0))
W(w_one_null, wctomb(NULL, 'x'))
W(w_one_null_over, wctomb(NULL, 0x3042))
W(w_all, wcstombs(narrow, abc, ROOM))
W(w_all_exact, wcstombs(narrow, abc, 3))
W(w_all_short, wcstombs(narrow, abc, 2))
W(w_all_zero, wcstombs(narrow, abc, 0))
W(w_all_high, wcstombs(narrow, high, ROOM))
W(w_all_over, wcstombs(narrow, over, ROOM))
W(w_all_over_after, wcstombs(narrow, over, 2))
W(w_all_first_over, wcstombs(narrow, first_over, ROOM))
W(w_all_empty, wcstombs(narrow, empty, ROOM))
W(w_all_long, wcstombs(narrow, long_text, ROOM))
W(w_count, wcstombs(NULL, long_text, 0))
W(w_count_small, wcstombs(NULL, long_text, 3))
W(w_count_over, wcstombs(NULL, over, 0))
W(w_null_from, wcstombs(narrow, NULL, ROOM))
W(w_null_from_count, wcstombs(NULL, NULL, 0))
W(w_null_from_zero, wcstombs(narrow, NULL, 0))
W(w_huge, wcstombs(narrow, abc, 0xFFFFFFFFu))
W(wl_all, _wcstombs_l(narrow, abc, ROOM, NULL))
W(wl_over, _wcstombs_l(narrow, over, ROOM, NULL))
W(wl_count, _wcstombs_l(NULL, high, 0, NULL))
W(wl_null_from, _wcstombs_l(narrow, NULL, ROOM, NULL))

static const Case CASES[] = {
    NAMED(m_one), NAMED(m_one_zero_size), NAMED(m_one_high), NAMED(m_one_ff), NAMED(m_one_nul), NAMED(m_one_nul_zero), NAMED(m_one_null_to),
    NAMED(m_one_null_from), NAMED(m_one_null_both), NAMED(m_all), NAMED(m_all_exact), NAMED(m_all_short), NAMED(m_all_zero), NAMED(m_all_high),
    NAMED(m_all_empty), NAMED(m_all_long), NAMED(m_count), NAMED(m_count_small), NAMED(m_null_from), NAMED(m_null_from_count), NAMED(m_null_from_zero),
    NAMED(m_huge), NAMED(ml_all), NAMED(ml_short), NAMED(ml_count), NAMED(ml_null_from), NAMED(w_one), NAMED(w_one_high), NAMED(w_one_over),
    NAMED(w_one_nul), NAMED(w_one_null), NAMED(w_one_null_over), NAMED(w_all), NAMED(w_all_exact), NAMED(w_all_short), NAMED(w_all_zero),
    NAMED(w_all_high), NAMED(w_all_over), NAMED(w_all_over_after), NAMED(w_all_first_over), NAMED(w_all_empty), NAMED(w_all_long), NAMED(w_count),
    NAMED(w_count_small), NAMED(w_count_over), NAMED(w_null_from), NAMED(w_null_from_count), NAMED(w_null_from_zero), NAMED(w_huge), NAMED(wl_all),
    NAMED(wl_over), NAMED(wl_count), NAMED(wl_null_from),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtmbs: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crtmbs: end\r\n");
    ExitProcess(42);
}
