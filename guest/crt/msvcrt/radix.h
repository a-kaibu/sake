/*
 * 数を文字列に書く関数のひな型。number.c が bytes.h と units.h の名前で一度ずつ取り込む。
 */

/* value を base の数字で書く。9 より大きい数字は 'a' から続く字。基数は確かめない: 1 なら書けない番地に着くまで書き続ける。 */
static UNIT *WRITE_NUMBER(u64 value, UNIT *text, unsigned int base, int negative) {
    UNIT *at = text;
    UNIT *left;
    if (negative) {
        *at++ = '-';
        value = 0u - value;
    }
    left = at;
    do {
        unsigned int digit = divide(&value, base);
        *at++ = (UNIT)(digit > 9 ? digit - 10 + 'a' : digit + '0');
    } while (value != 0);
    *at-- = 0;
    for (; left < at; left++, at--) {
        UNIT last = *at;
        *at = *left;
        *left = last;
    }
    return text;
}

/* 負の符号を書くのは基数 10 だけで、他の基数では符号なしの値として書く。 */
UNIT *ITO(int value, UNIT *text, int base) {
    return base == 10 && value < 0 ? WRITE_NUMBER((u64)(long long)value, text, 10, 1)
                                   : WRITE_NUMBER((unsigned int)value, text, (unsigned int)base, 0);
}

UNIT *LTO(long value, UNIT *text, int base) {
    return ITO((int)value, text, base);
}

UNIT *ULTO(unsigned long value, UNIT *text, int base) {
    return WRITE_NUMBER(value, text, (unsigned int)base, 0);
}

UNIT *I64TO(long long value, UNIT *text, int base) {
    return WRITE_NUMBER((u64)value, text, (unsigned int)base, base == 10 && value < 0);
}

UNIT *UI64TO(unsigned long long value, UNIT *text, int base) {
    return WRITE_NUMBER(value, text, (unsigned int)base, 0);
}
