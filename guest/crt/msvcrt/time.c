#include "internal.h"

/* ---- 時刻 (time) ------------------------------------------------------------------------- */

/* 1970 年 1 月 1 日 0 時 (UTC) の FILETIME。 */
#define UNIX_EPOCH 116444736000000000ull

/* msvcrt の time と同じ: GetSystemTimeAsFileTime の UTC を 1970 年からの秒にし、timer があれば書く。
 * 32 ビットの time_t で表せない時刻 (1970 年より前と 2038 年 1 月 19 日 3 時 14 分 7 秒より後) は
 * Windows で測っていないので止める。 */
long time(long *timer) {
    unsigned long long now = 0;
    unsigned long long seconds;
    GetSystemTimeAsFileTime(&now);
    if (now < UNIX_EPOCH) {
        CrtUnsupported("time", "1970 年より前の時刻");
        return -1;
    }
    /* 100 ナノ秒から秒へ: 10^7 を 10^4 と 10^3 に分けて割る (output.c の divide は 16 ビットまでの基数)。 */
    seconds = now - UNIX_EPOCH;
    divide(&seconds, 10000u);
    divide(&seconds, 1000u);
    if (seconds > 0x7FFFFFFFull) {
        CrtUnsupported("time", "2038 年 1 月 19 日より後の時刻");
        return -1;
    }
    if (timer != NULL) {
        *timer = (long)seconds;
    }
    return (long)seconds;
}
