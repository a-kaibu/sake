#include "internal.h"

/* ---- 並べ替えと二分探索 --------------------------------------------------------------------- */

/* Windows の msvcrt の qsort と同じ手順 (比べる関数を呼ぶ順と回数、等しい要素の並びが同じになる):
 * 8 個以下の範囲は最大を末尾へ移す選択で並べ、それより長い範囲は先頭・中央・末尾の三つを並べて
 * 中央を軸に分け、短い側を先に (長い側を積んで) 続ける。 */

#define CUTOFF 8
#define STACK_SIZE (8 * sizeof(void *) - 2)

typedef int(__cdecl *Compare)(const void *, const void *);
typedef int(__cdecl *ContextCompare)(void *, const void *, const void *);

/* 比べる関数。qsort と bsearch は plain、qsort_s と bsearch_s は文脈を先に渡す told。 */
typedef struct {
    Compare plain;
    ContextCompare told;
    void *context;
} Comparing;

static int compared(const Comparing *by, const void *a, const void *b) {
    return by->plain != NULL ? by->plain(a, b) : by->told(by->context, a, b);
}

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

static void short_sort(char *lo, char *hi, size_t width, const Comparing *by) {
    char *p;
    char *max;
    while (hi > lo) {
        max = lo;
        for (p = lo + width; p <= hi; p += width) {
            if (compared(by, p, max) > 0) {
                max = p;
            }
        }
        swap(max, hi, width);
        hi -= width;
    }
}

/* 並べる物が無いか。引数の誤りはここで知らせる。 */
static int nothing_to_sort(const void *base, size_t count, size_t width, int comparable) {
    if ((base == NULL && count != 0) || width == 0 || !comparable) {
        invalid_parameter();
        return 1;
    }
    return count < 2;
}

static void sorted(void *base, size_t count, size_t width, const Comparing *by) {
    char *lo;
    char *hi;
    char *mid;
    char *loguy;
    char *higuy;
    size_t size;
    char *lo_stack[STACK_SIZE];
    char *hi_stack[STACK_SIZE];
    int top = 0;
    lo = (char *)base;
    hi = (char *)base + width * (count - 1);
    for (;;) {
        size = (size_t)(hi - lo) / width + 1;
        if (size <= CUTOFF) {
            short_sort(lo, hi, width, by);
        } else {
            mid = lo + (size / 2) * width;
            if (compared(by, lo, mid) > 0) {
                swap(lo, mid, width);
            }
            if (compared(by, lo, hi) > 0) {
                swap(lo, hi, width);
            }
            if (compared(by, mid, hi) > 0) {
                swap(mid, hi, width);
            }
            loguy = lo;
            higuy = hi;
            for (;;) {
                if (mid > loguy) {
                    do {
                        loguy += width;
                    } while (loguy < mid && compared(by, loguy, mid) <= 0);
                }
                if (mid <= loguy) {
                    do {
                        loguy += width;
                    } while (loguy <= hi && compared(by, loguy, mid) <= 0);
                }
                do {
                    higuy -= width;
                } while (higuy > mid && compared(by, higuy, mid) > 0);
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
                } while (higuy > mid && compared(by, higuy, mid) == 0);
            }
            if (mid >= higuy) {
                do {
                    higuy -= width;
                } while (higuy > lo && compared(by, higuy, mid) == 0);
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

void qsort(void *base, size_t count, size_t width, Compare compare) {
    Comparing by = {compare, NULL, NULL};
    if (!nothing_to_sort(base, count, width, compare != NULL)) {
        sorted(base, count, width, &by);
    }
}

void qsort_s(void *base, size_t count, size_t width, ContextCompare compare, void *context) {
    Comparing by = {NULL, compare, context};
    if (!nothing_to_sort(base, count, width, compare != NULL)) {
        sorted(base, count, width, &by);
    }
}

/* Windows の msvcrt の bsearch と同じ手順 (比べる要素の順と、等しい要素が並ぶときに見つける位置が同じになる): 残りが偶数なら
 * 前寄りの中央を見る。要素が無くても、比べる関数と幅は確かめる。 */
static void *searched(const void *key, const void *base, size_t count, size_t width, const Comparing *by, int comparable) {
    const char *lo = (const char *)base;
    if ((base == NULL && count != 0) || width == 0 || !comparable) {
        invalid_parameter();
        return NULL;
    }
    while (count != 0) {
        size_t half = count / 2;
        size_t before = count % 2 != 0 ? half : half - 1;
        const char *middle = lo + before * width;
        int order = compared(by, key, middle);
        if (order == 0) {
            return (void *)middle;
        }
        if (order < 0) {
            count = before;
        } else {
            lo = middle + width;
            count = half;
        }
    }
    return NULL;
}

void *bsearch(const void *key, const void *base, size_t count, size_t width, Compare compare) {
    Comparing by = {compare, NULL, NULL};
    return searched(key, base, count, width, &by, compare != NULL);
}

void *bsearch_s(const void *key, const void *base, size_t count, size_t width, ContextCompare compare, void *context) {
    Comparing by = {NULL, compare, context};
    return searched(key, base, count, width, &by, compare != NULL);
}

/* ---- 順に探す (_lfind・_lsearch) ----------------------------------------------------------- */

void *_lfind(const void *key, const void *base, unsigned int *count, unsigned int width, Compare compare) {
    unsigned int index;
    if (key == NULL || count == NULL || (base == NULL && *count != 0) || width == 0 || compare == NULL) {
        invalid_parameter();
        return NULL;
    }
    for (index = 0; index < *count; index++) {
        const char *element = (const char *)base + (size_t)index * width;
        if (compare(key, element) == 0) {
            return (void *)element;
        }
    }
    return NULL;
}

/* 無ければ末尾に写して数を増やし、写した所を返す。 */
void *_lsearch(const void *key, void *base, unsigned int *count, unsigned int width, Compare compare) {
    void *found;
    char *end;
    if (key == NULL || count == NULL || base == NULL || width == 0 || compare == NULL) {
        invalid_parameter();
        return NULL;
    }
    found = _lfind(key, base, count, width, compare);
    if (found != NULL) {
        return found;
    }
    end = (char *)base + (size_t)*count * width;
    memcpy(end, key, width);
    *count += 1u;
    return end;
}
