/*
 * msvcrt.dll の _nextafter と _time32。
 *
 * 一行は `札=[答えの上の語 下の語] errno N` (errno は変わった時だけ)。n.* は _nextafter。t.* は _time32 と time の差 (0 か 1) と、
 * 入れ物に書いた値が答えと同じか。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

IMPORT double _nextafter(double x, double y);
IMPORT long _time32(long *timer);
IMPORT long time(long *timer);

int _fltused = 1;

typedef union {
    double value;
    DWORD words[2];
} Bits;

static DWORD after(DWORD xh, DWORD xl, DWORD yh, DWORD yl) {
    Bits x;
    Bits y;
    Bits got;
    x.words[0] = xl;
    x.words[1] = xh;
    y.words[0] = yl;
    y.words[1] = yh;
    got.value = _nextafter(x.value, y.value);
    add('[');
    add_number(got.words[1]);
    add(' ');
    add_number(got.words[0]);
    add(']');
    return 0;
}

ROW(n_up, after(0x3FF00000,0,0x40000000,0))
ROW(n_down, after(0x3FF00000,0,0,0))
ROW(n_same, after(0x3FF00000,0,0x3FF00000,0))
ROW(n_zero_up, after(0,0,0x3FF00000,0))
ROW(n_zero_down, after(0,0,0xBFF00000,0))
ROW(n_negzero_up, after(0x80000000,0,0x3FF00000,0))
ROW(n_zero_negzero, after(0,0,0x80000000,0))
ROW(n_negzero_zero, after(0x80000000,0,0,0))
ROW(n_neg_to_zero, after(0xBFF00000,0,0,0))
ROW(n_neg_away, after(0xBFF00000,0,0xC0000000,0))
ROW(n_carry, after(0x3FEFFFFF,0xFFFFFFFF,0x40000000,0))
ROW(n_borrow, after(0x3FF00000,0,0x3FE00000,0))
ROW(n_max_up, after(0x7FEFFFFF,0xFFFFFFFF,0x7FF00000,0))
ROW(n_inf_down, after(0x7FF00000,0,0,0))
ROW(n_inf_inf, after(0x7FF00000,0,0x7FF00000,0))
ROW(n_neginf_up, after(0xFFF00000,0,0,0))
ROW(n_min_down, after(0,1,0,0))
ROW(n_min_up, after(0x80000000,1,0,0))
ROW(n_min_across, after(0x80000000,1,0x3FF00000,0))
ROW(n_denormal_up, after(0,1,0x3FF00000,0))
ROW(n_denormal_edge, after(0x000FFFFF,0xFFFFFFFF,0x3FF00000,0))
ROW(n_normal_down, after(0x00100000,0,0,0))
ROW(n_nan_x, after(0x7FF80000,1,0x3FF00000,0))
ROW(n_nan_y, after(0x3FF00000,0,0x7FF80000,2))
ROW(n_snan_x, after(0x7FF00000,1,0x3FF00000,0))
ROW(n_nan_both, after(0x7FF80000,1,0x7FF80000,2))
ROW(n_snan_y, after(0x3FF00000,0,0xFFF00000,3))
ROW(t_null, (_time32(NULL) - time(NULL)) * (_time32(NULL) - time(NULL)) <= 1)

static DWORD written(void) {
    long stored = 0;
    long got = _time32(&stored);
    return got == stored && got != 0;
}

ROW(t_written, written())

static const Case CASES[] = {
    NAMED(n_up), NAMED(n_down), NAMED(n_same), NAMED(n_zero_up), NAMED(n_zero_down), NAMED(n_negzero_up), NAMED(n_zero_negzero), NAMED(n_negzero_zero), NAMED(n_neg_to_zero), NAMED(n_neg_away), NAMED(n_carry), NAMED(n_borrow), NAMED(n_max_up), NAMED(n_inf_down), NAMED(n_inf_inf), NAMED(n_neginf_up), NAMED(n_min_down), NAMED(n_min_up), NAMED(n_min_across), NAMED(n_denormal_up), NAMED(n_denormal_edge), NAMED(n_normal_down), NAMED(n_nan_x), NAMED(n_nan_y), NAMED(n_snan_x), NAMED(n_nan_both), NAMED(n_snan_y), NAMED(t_null), NAMED(t_written),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtnext: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crtnext: end\r\n");
    ExitProcess(42);
}
