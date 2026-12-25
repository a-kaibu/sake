/*
 * msvcrt.dll の照合と変形 (strcoll・wcscoll・_wcscoll_l・strxfrm・wcsxfrm・_wcsxfrm_l) と _strtod_l。"C" のロケール。
 *
 * 一行は `札[書かれた単位]=答え 最後のエラー errno N`。入れ物は前に `~` で埋め、8 単位を書く。c は狭い字、w は広い字。
 * d.* は _strtod_l の答えの倍精度の 64 ビット (上の語、下の語) と、読んだ文字の数。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

typedef unsigned short WCHAR;
IMPORT int strcoll(const char *a, const char *b);
IMPORT int wcscoll(const WCHAR *a, const WCHAR *b);
IMPORT int _wcscoll_l(const WCHAR *a, const WCHAR *b, void *locale);
IMPORT size_t strxfrm(char *to, const char *from, size_t size);
IMPORT size_t wcsxfrm(WCHAR *to, const WCHAR *from, size_t size);
IMPORT size_t _wcsxfrm_l(WCHAR *to, const WCHAR *from, size_t size, void *locale);
IMPORT double strtod(const char *text, char **end);
IMPORT double atof(const char *text);
IMPORT double _strtod_l(const char *text, char **end, void *locale);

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

#define N(name, call) ROW(name, (fill(), narrows((DWORD)(call))))
#define U(name, call) ROW(name, (fill(), wides((DWORD)(call))))

static const WCHAR abc[] = {'a', 'b', 'c', 0};
static const WCHAR abd[] = {'a', 'b', 'd', 0};
static const WCHAR ab[] = {'a', 'b', 0};
static const WCHAR upper[] = {'A', 'B', 'C', 0};
static const WCHAR high[] = {0x80, 0};
static const WCHAR higher[] = {0x3042, 0};
static const WCHAR none[] = {0};
static const WCHAR digits[] = {'0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 0};

ROW(c_equal, strcoll("abc", "abc"))
ROW(c_less, strcoll("abc", "abz"))
ROW(c_more, strcoll("abz", "abc"))
ROW(c_prefix, strcoll("ab", "abc"))
ROW(c_case, strcoll("abc", "ABC"))
ROW(c_high, strcoll("\x80", "a"))
ROW(c_null_a, strcoll(NULL, "a"))
ROW(c_null_b, strcoll("a", NULL))
ROW(w_equal, wcscoll(abc, abc))
ROW(w_less, wcscoll(abc, abd))
ROW(w_more, wcscoll(abd, abc))
ROW(w_prefix, wcscoll(ab, abc))
ROW(w_case, wcscoll(abc, upper))
ROW(w_high, wcscoll(higher, high))
ROW(w_low, wcscoll(high, higher))
ROW(w_empty, wcscoll(none, abc))
ROW(w_null_a, wcscoll(NULL, abc))
ROW(w_null_b, wcscoll(abc, NULL))
ROW(wl_less, _wcscoll_l(abc, abd, NULL))
ROW(wl_more, _wcscoll_l(upper, ab, NULL))
ROW(wl_null, _wcscoll_l(NULL, abc, NULL))
N(cx_all, strxfrm(narrow, "abc", ROOM))
N(cx_exact, strxfrm(narrow, "abc", 3))
N(cx_fit, strxfrm(narrow, "abc", 4))
N(cx_short, strxfrm(narrow, "abc", 2))
N(cx_zero, strxfrm(narrow, "abc", 0))
N(cx_long, strxfrm(narrow, "0123456789", ROOM))
N(cx_count, strxfrm(NULL, "0123456789", 0))
N(cx_null_to, strxfrm(NULL, "abc", 4))
N(cx_null_from, strxfrm(narrow, NULL, ROOM))
N(cx_null_from_zero, strxfrm(narrow, NULL, 0))
N(cx_huge, strxfrm(narrow, "abc", 0xFFFFFFFFu))
U(wx_all, wcsxfrm(wide, abc, ROOM))
U(wx_exact, wcsxfrm(wide, abc, 3))
U(wx_fit, wcsxfrm(wide, abc, 4))
U(wx_short, wcsxfrm(wide, abc, 2))
U(wx_zero, wcsxfrm(wide, abc, 0))
U(wx_long, wcsxfrm(wide, digits, ROOM))
U(wx_high, wcsxfrm(wide, higher, ROOM))
U(wx_count, wcsxfrm(NULL, digits, 0))
U(wx_null_to, wcsxfrm(NULL, abc, 4))
U(wx_null_from, wcsxfrm(wide, NULL, ROOM))
U(wx_null_from_zero, wcsxfrm(wide, NULL, 0))
U(wx_huge, wcsxfrm(wide, abc, 0xFFFFFFFFu))
U(wxl_all, _wcsxfrm_l(wide, abc, ROOM, NULL))
U(wxl_short, _wcsxfrm_l(wide, abc, 2, NULL))
U(wxl_null_from, _wcsxfrm_l(wide, NULL, ROOM, NULL))

int _fltused = 1;

static DWORD parsed(const char *text, int with_end) {
    char *end = (char *)text;
    union {
        double value;
        DWORD words[2];
    } got;
    got.value = _strtod_l(text, with_end ? &end : NULL, NULL);
    add('[');
    add_number(got.words[1]);
    add(' ');
    add_number(got.words[0]);
    add(']');
    return text == NULL ? 0 : (DWORD)(end - text);
}

static DWORD plain(const char *text) {
    char *end = (char *)text;
    union {
        double value;
        DWORD words[2];
    } got;
    got.value = strtod(text, &end);
    add('[');
    add_number(got.words[1]);
    add(' ');
    add_number(got.words[0]);
    add(']');
    return (DWORD)(end - text);
}

ROW(s_plain, plain("1.5"))
ROW(s_none, plain("abc"))
ROW(s_huge, plain("1e999"))
ROW(s_hex, plain("0x10"))
ROW(f_plain, atof("1.5") != 1.5)
ROW(f_none, atof("abc") != 0.0)
ROW(f_huge, atof("1e999") == 0.0)
ROW(d_plain, parsed("1.5", 1))
ROW(d_spaces, parsed("  -2.25e2x", 1))
ROW(d_none, parsed("abc", 1))
ROW(d_no_end, parsed("3", 0))
ROW(d_huge, parsed("1e999", 1))
ROW(d_tiny, parsed("1e-999", 1))
ROW(d_hex, parsed("0x10", 1))
ROW(d_inf, parsed("inf", 1))
ROW(d_exponent_d, parsed("1d3", 1))
ROW(d_null, parsed(NULL, 0))

static const Case CASES[] = {
    NAMED(c_equal), NAMED(c_less), NAMED(c_more), NAMED(c_prefix), NAMED(c_case), NAMED(c_high), NAMED(c_null_a), NAMED(c_null_b), NAMED(w_equal), NAMED(w_less), NAMED(w_more), NAMED(w_prefix), NAMED(w_case), NAMED(w_high), NAMED(w_low), NAMED(w_empty), NAMED(w_null_a), NAMED(w_null_b), NAMED(wl_less), NAMED(wl_more), NAMED(wl_null), NAMED(cx_all), NAMED(cx_exact), NAMED(cx_fit), NAMED(cx_short), NAMED(cx_zero), NAMED(cx_long), NAMED(cx_count), NAMED(cx_null_to), NAMED(cx_null_from), NAMED(cx_null_from_zero), NAMED(cx_huge), NAMED(wx_all), NAMED(wx_exact), NAMED(wx_fit), NAMED(wx_short), NAMED(wx_zero), NAMED(wx_long), NAMED(wx_high), NAMED(wx_count), NAMED(wx_null_to), NAMED(wx_null_from), NAMED(wx_null_from_zero), NAMED(wx_huge), NAMED(wxl_all), NAMED(wxl_short), NAMED(wxl_null_from), NAMED(s_plain), NAMED(s_none), NAMED(s_huge), NAMED(s_hex), NAMED(f_plain), NAMED(f_none), NAMED(f_huge), NAMED(d_plain), NAMED(d_spaces), NAMED(d_none), NAMED(d_no_end), NAMED(d_huge), NAMED(d_tiny), NAMED(d_hex), NAMED(d_inf), NAMED(d_exponent_d), NAMED(d_null),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtcoll: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crtcoll: end\r\n");
    ExitProcess(42);
}
