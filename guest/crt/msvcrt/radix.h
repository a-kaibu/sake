/*
 * 数を文字列に書く関数のひな型。number.c が bytes.h と units.h の名前で一度ずつ取り込む。
 */

/* value を base の数字で、size 単位の text に終わりの 0 まで書く。9 より大きい数字は 'a' から続く字。入らなければ、書いた所まで (下の桁から)
 * を残して 0 を返す。基数は確かめない: 大きさを限らず基数が 1 なら、書けない番地に着くまで書き続ける。 */
static int WRITE_NUMBER(u64 value, UNIT *text, size_t size, unsigned int base, int negative) {
    size_t left = 0;
    size_t right = 0;
    if (negative) {
        text[right++] = '-';
        value = 0u - value;
        left = 1;
    }
    do {
        unsigned int digit = divide(&value, base);
        text[right++] = (UNIT)(digit > 9 ? digit - 10 + 'a' : digit + '0');
    } while (value != 0 && right < size);
    if (right >= size) {
        return 0;
    }
    text[right--] = 0;
    for (; left < right; left++, right--) {
        UNIT last = text[right];
        text[right] = text[left];
        text[left] = last;
    }
    return 1;
}

/* 負の符号を書くのは基数 10 だけで、他の基数では符号なしの値として書く。 */
UNIT *ITO(int value, UNIT *text, int base) {
    int negative = base == 10 && value < 0;
    WRITE_NUMBER(negative ? (u64)(long long)value : (unsigned int)value, text, UNLIMITED, (unsigned int)base, negative);
    return text;
}

UNIT *LTO(long value, UNIT *text, int base) {
    return ITO((int)value, text, base);
}

UNIT *ULTO(unsigned long value, UNIT *text, int base) {
    WRITE_NUMBER(value, text, UNLIMITED, (unsigned int)base, 0);
    return text;
}

UNIT *I64TO(long long value, UNIT *text, int base) {
    WRITE_NUMBER((u64)value, text, UNLIMITED, (unsigned int)base, base == 10 && value < 0);
    return text;
}

UNIT *UI64TO(unsigned long long value, UNIT *text, int base) {
    WRITE_NUMBER(value, text, UNLIMITED, (unsigned int)base, 0);
    return text;
}

/* 引数を確かめてから書く。符号と一桁と終わりの 0 が入らない大きさは、基数より先に確かめる。失敗は空の文字列。 */
static int WRITE_CHECKED(u64 value, UNIT *text, size_t size, int base, int negative) {
    int error = 0;
    if (text == NULL || size == 0) {
        invalid_parameter();
        return EINVAL;
    }
    if (size <= (negative ? 2u : 1u)) {
        error = ERANGE;
    } else if (base < 2 || base > 36) {
        error = EINVAL;
    } else if (!WRITE_NUMBER(value, text, size, (unsigned int)base, negative)) {
        error = ERANGE;
    }
    if (error != 0) {
        text[0] = 0;
        refuse(error);
    }
    return error;
}

int ITO_S(int value, UNIT *text, size_t size, int base) {
    int negative = base == 10 && value < 0;
    return WRITE_CHECKED(negative ? (u64)(long long)value : (unsigned int)value, text, size, base, negative);
}

int LTO_S(long value, UNIT *text, size_t size, int base) {
    return ITO_S((int)value, text, size, base);
}

int ULTO_S(unsigned long value, UNIT *text, size_t size, int base) {
    return WRITE_CHECKED(value, text, size, base, 0);
}

int I64TO_S(long long value, UNIT *text, size_t size, int base) {
    return WRITE_CHECKED((u64)value, text, size, base, base == 10 && value < 0);
}

int UI64TO_S(unsigned long long value, UNIT *text, size_t size, int base) {
    return WRITE_CHECKED(value, text, size, base, 0);
}
