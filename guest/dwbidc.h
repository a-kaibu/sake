/* AnalyzeBidi の字の分類を書くゲストの共通部分。 */
#include "dwbidi.h"

/* `first` から `last` の字を三つの文脈に置き、段落を改行で区切って分析して、同じ階層の続く範囲を書く。 */
static void classes(DWORD first, DWORD last) {
    static WCHAR s[16384];
    static char now[64], before[64];
    DWORD start = first, from, point;
    before[0] = 0;
    for (from = first; from <= last; from += 1024) {
        DWORD n = 0, i, k;
        static DWORD at_of[1024];
        DWORD count = last - from < 1023 ? last - from + 1 : 1024;
        for (i = 0; i < count; i++) {
            WCHAR high = 0, low = 0;
            point = from + i;
            if (point >= 0x10000) {
                high = (WCHAR)(0xd800 + ((point - 0x10000) >> 10));
                low = (WCHAR)(0xdc00 + (point & 0x3ff));
            } else {
                low = (WCHAR)point;
            }
            at_of[i] = n;
            /* c 1+1 | א1+c1 | א1 c。段落の区切りで分ける。 */
            for (k = 0; k < 3; k++) {
                if (k == 1) {
                    s[n++] = 0x05d0;
                    s[n++] = '1';
                    s[n++] = '+';
                } else if (k == 2) {
                    s[n++] = 0x05d0;
                    s[n++] = '1';
                }
                if (high != 0) {
                    s[n++] = high;
                }
                s[n++] = low;
                if (k == 0) {
                    s[n++] = '1';
                    s[n++] = '+';
                    s[n++] = '1';
                } else if (k == 1) {
                    s[n++] = '1';
                }
                s[n++] = 0x2029;
            }
        }
        source_reading = 0;
        analyze(s, n, 0, n);
        for (i = 0; i < count; i++) {
            DWORD end = i + 1 < count ? at_of[i + 1] : n, j, m = 0;
            point = from + i;
            for (j = at_of[i]; j < end && m + 2 < sizeof now; j++) {
                now[m++] = (char)('0' + level_of[j]);
                now[m++] = (char)('0' + explicit_of[j]);
            }
            now[m] = 0;
            for (j = 0; now[j] != 0 && now[j] == before[j]; j++) {}
            if (point != first && now[j] != before[j]) {
                add_hex(start, 6);
                add("-");
                add_hex(point - 1, 6);
                add(" ");
                add(before);
                flush();
                start = point;
            }
            for (j = 0; (before[j] = now[j]) != 0; j++) {}
        }
    }
    add_hex(start, 6);
    add("-");
    add_hex(last, 6);
    add(" ");
    add(before);
    flush();
}
