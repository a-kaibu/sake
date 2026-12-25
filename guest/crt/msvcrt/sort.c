#include "internal.h"

/* ---- 並べ替え ------------------------------------------------------------------------------ */

/* Windows の msvcrt の qsort と同じ手順 (比べる関数を呼ぶ順と回数、等しい要素の並びが同じになる):
 * 8 個以下の範囲は最大を末尾へ移す選択で並べ、それより長い範囲は先頭・中央・末尾の三つを並べて
 * 中央を軸に分け、短い側を先に (長い側を積んで) 続ける。 */

#define CUTOFF 8
#define STACK_SIZE (8 * sizeof(void *) - 2)

typedef int(__cdecl *Compare)(const void *, const void *);

static void swap(char *a, char *b, size_t width) {
    char t;
    if (a != b) {
        while (width-- != 0) {
            t = *a;
            *a++ = *b;
            *b++ = t;
        }
    }
}

static void short_sort(char *lo, char *hi, size_t width, Compare compare) {
    char *p;
    char *max;
    while (hi > lo) {
        max = lo;
        for (p = lo + width; p <= hi; p += width) {
            if (compare(p, max) > 0) {
                max = p;
            }
        }
        swap(max, hi, width);
        hi -= width;
    }
}

void qsort(void *base, size_t count, size_t width, Compare compare) {
    char *lo;
    char *hi;
    char *mid;
    char *loguy;
    char *higuy;
    size_t size;
    char *lo_stack[STACK_SIZE];
    char *hi_stack[STACK_SIZE];
    int top = 0;
    if (base == NULL || count < 2 || width == 0 || compare == NULL) {
        return;
    }
    lo = (char *)base;
    hi = (char *)base + width * (count - 1);
    for (;;) {
        size = (size_t)(hi - lo) / width + 1;
        if (size <= CUTOFF) {
            short_sort(lo, hi, width, compare);
        } else {
            mid = lo + (size / 2) * width;
            if (compare(lo, mid) > 0) {
                swap(lo, mid, width);
            }
            if (compare(lo, hi) > 0) {
                swap(lo, hi, width);
            }
            if (compare(mid, hi) > 0) {
                swap(mid, hi, width);
            }
            loguy = lo;
            higuy = hi;
            for (;;) {
                if (mid > loguy) {
                    do {
                        loguy += width;
                    } while (loguy < mid && compare(loguy, mid) <= 0);
                }
                if (mid <= loguy) {
                    do {
                        loguy += width;
                    } while (loguy <= hi && compare(loguy, mid) <= 0);
                }
                do {
                    higuy -= width;
                } while (higuy > mid && compare(higuy, mid) > 0);
                if (higuy < loguy) {
                    break;
                }
                swap(loguy, higuy, width);
                if (mid == higuy) {
                    mid = loguy;
                }
            }
            higuy += width;
            if (mid < higuy) {
                do {
                    higuy -= width;
                } while (higuy > mid && compare(higuy, mid) == 0);
            }
            if (mid >= higuy) {
                do {
                    higuy -= width;
                } while (higuy > lo && compare(higuy, mid) == 0);
            }
            if (higuy - lo >= hi - loguy) {
                if (lo < higuy) {
                    lo_stack[top] = lo;
                    hi_stack[top] = higuy;
                    ++top;
                }
                if (loguy < hi) {
                    lo = loguy;
                    continue;
                }
            } else {
                if (loguy < hi) {
                    lo_stack[top] = loguy;
                    hi_stack[top] = hi;
                    ++top;
                }
                if (lo < higuy) {
                    hi = higuy;
                    continue;
                }
            }
        }
        if (top == 0) {
            return;
        }
        --top;
        lo = lo_stack[top];
        hi = hi_stack[top];
    }
}
