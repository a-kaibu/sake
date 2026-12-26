/* 中央値分割のパレットが、しきい値があるとき透明な黒を足す源の形式の測定 (ゲストの源と、そのビットマップ)。 */
#include "wicguestcut.h"

void entry(void) {
    static const DWORD from[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 22};
    DWORD k, i, t, n;
    opened();
    for (i = 0; i < 20; i++) {
        for (n = 0; n < 2; n++) {
            put(formats[from[i]].name);
            said("native", n);
            for (t = 0; t < 2; t++) {
                void *made = NULL, *palette = NULL, *copy = NULL;
                void *under = &source;
                DWORD colors[256], got = 0, sum = 0, clear = 0;
                start(from[i]);
                if (n) { CALL3(wic, NEW_BITMAP_SOURCE, &source, 2, &copy); under = copy; }
                CALL1(wic, NEW_CONVERTER, &made);
                told("in", CALL7(made, 8, under, &formats[F_IDX8].guid, 0, NULL, 0, t ? 0x40490000 : 0, 1));
                CALL1(wic, NEW_PALETTE, &palette);
                CALL1(made, 6, palette);
                CALL3(palette, PALETTE_COLORS, 256, colors, &got);
                for (k = 0; k < got; k++) { sum = sum * 31 + colors[k]; if ((colors[k] >> 24) == 0) clear++; }
                said("got", got);
                said("sum", sum);
                said("clear", clear);
                RELEASE(palette);
                RELEASE(made);
                if (copy) RELEASE(copy);
                ended();
            }
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
