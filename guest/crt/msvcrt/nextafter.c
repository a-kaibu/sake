#include "internal.h"

/* ---- 隣の倍精度の数 (_nextafter) ------------------------------------------------------------------------ */

#define DOUBLE_SIGN 0x8000000000000000ull
#define DOUBLE_INFINITE 0x7FF0000000000000ull
#define DOUBLE_QUIET 0x0008000000000000ull

/* 符号を除いた大きさが無限大より大きければ NaN。 */
static int not_number(unsigned long long bits) {
    return (bits & ~DOUBLE_SIGN) > DOUBLE_INFINITE;
}


/* x の、y の側の隣の数。等しければ x (+0 と -0 も)。NaN は x、x が数なら y を静かにして返し errno は EDOM。有限の数から
 * 無限大へ出たら errno は ERANGE (Windows 実機の guest/crtnext.golden)。 */
double _nextafter(double x, double y) {
    unsigned long long from;
    unsigned long long to;
    memcpy(&from, &x, sizeof(from));
    memcpy(&to, &y, sizeof(to));
    if (not_number(from) || not_number(to)) {
        set_errno(EDOM);
        from = (not_number(from) ? from : to) | DOUBLE_QUIET;
    } else if (from != to && ((from | to) & ~DOUBLE_SIGN) != 0) {
        /* 大きさを 1 増やすか減らす。0 からは y の符号の一番小さい数。 */
        if ((from & ~DOUBLE_SIGN) == 0) {
            from = (to & DOUBLE_SIGN) | 1;
        } else {
            int larger = (from & ~DOUBLE_SIGN) < (to & ~DOUBLE_SIGN);
            int same_sign = ((from ^ to) & DOUBLE_SIGN) == 0;
            from = same_sign && larger ? from + 1 : from - 1;
            /* 無限大になるのは、有限の一番大きい数から外へ出た時だけ。 */
            if ((from & ~DOUBLE_SIGN) == DOUBLE_INFINITE) {
                set_errno(ERANGE);
            }
        }
    }
    memcpy(&x, &from, sizeof(x));
    return x;
}
