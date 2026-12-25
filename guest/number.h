/* 符号の付いた整数を書く。 */
#ifndef SAKE_GUEST_NUMBER_H
#define SAKE_GUEST_NUMBER_H

#include "answer.h"

/* 符号の付いた十進。 */
static inline void number(int value) {
    char text[12];
    int at = 11;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    text[11] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest);
    put(value < 0 ? "-" : "");
    put(text + at);
}

#endif
