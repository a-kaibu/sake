/* 画素の行を、同じ値の続きを `<値>x<数>` にまとめて書く手続き。 */
#ifndef SAKE_GUEST_ROWS_H
#define SAKE_GUEST_ROWS_H

#include "out.h"

static void rows(const char *name, const DWORD *from, int stride, int width, int height) {
    int y;
    for (y = 0; y < height; y++) {
        int x = 0;
        put(name);
        put(" row");
        put_hex((DWORD)y);
        while (x < width) {
            DWORD v = from[y * stride + x];
            int n = 1;
            while (x + n < width && from[y * stride + x + n] == v) {
                n++;
            }
            put(" ");
            put_hex(v);
            if (n != 1) {
                put("x");
                put_hex((DWORD)n);
            }
            x += n;
        }
        put("\r\n");
    }
}

#endif
