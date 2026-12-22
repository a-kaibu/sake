/*
 * 文字列の数を読む関数のひな型。number.c が bytes.h と units.h の名前で一度ずつ取り込む。DIGIT_OF は字の数字の値、SPACE_IS は空白か。
 */

/* 空白、符号、基数 0 なら接頭辞で基数を決め、16 なら
 * 0x を読み飛ばす。数字が一つも無ければ 0 で、終わりの位置は元の列の先頭。範囲を越えたら ERANGE で
 * 端の値にする (符号なしは幅の最大)。負の符号は最後に値を符号反転する (符号なしも)。32 ビットの幅は、引数が正しければ
 * 初めに errno を 0 にする。 */
static u64 READ_NUMBER(const UNIT *text, UNIT **end, int base, int flags, const Width *width) {
    const PLAIN *p = (const PLAIN *)text;
    u64 number = 0;
    unsigned int digit;
    int c;
    if (end != NULL) {
        *end = (UNIT *)text;
    }
    if (text == NULL || !(base == 0 || (base >= 2 && base <= 36))) {
        invalid_parameter();
        return 0;
    }
    if (width == &WIDTH32) {
        set_errno(0);
    }
    c = *p++;
    while (SPACE_IS((PLAIN)c)) {
        c = *p++;
    }
    if (c == '-') {
        flags |= FLAG_NEGATIVE;
        c = *p++;
    } else if (c == '+') {
        c = *p++;
    }
    if (base == 0) {
        if (DIGIT_OF(c) != 0) {
            base = 10;
        } else if (*p == 'x' || *p == 'X') {
            base = 16;
        } else {
            base = 8;
        }
    }
    if (base == 16 && DIGIT_OF(c) == 0 && (*p == 'x' || *p == 'X')) {
        ++p;
        c = *p++;
    }
    for (;;) {
        digit = DIGIT_OF(c);
        if (digit >= (unsigned int)base) {
            break;
        }
        flags |= FLAG_DIGIT;
        if (!append_digit(&number, (unsigned int)base, digit, width->unsigned_max)) {
            flags |= FLAG_OVERFLOW;
        }
        c = *p++;
    }
    --p;
    if (!(flags & FLAG_DIGIT)) {
        p = (const PLAIN *)text;
        number = 0;
    } else if ((flags & FLAG_OVERFLOW) ||
               (!(flags & FLAG_UNSIGNED) && (((flags & FLAG_NEGATIVE) && number > width->signed_max + 1u) ||
                                             (!(flags & FLAG_NEGATIVE) && number > width->signed_max)))) {
        set_errno(ERANGE);
        number = edge(flags, width);
    }
    if (end != NULL) {
        *end = (UNIT *)p;
    }
    if (flags & FLAG_NEGATIVE) {
        number = 0u - number;
    }
    return number;
}

long TO_LONG(const UNIT *text, UNIT **end, int base) {
    return (long)READ_NUMBER(text, end, base, 0, &WIDTH32);
}

unsigned long TO_ULONG(const UNIT *text, UNIT **end, int base) {
    return (unsigned long)READ_NUMBER(text, end, base, FLAG_UNSIGNED, &WIDTH32);
}

long long TO_I64(const UNIT *text, UNIT **end, int base) {
    return (long long)READ_NUMBER(text, end, base, 0, &WIDTH64);
}

unsigned long long TO_UI64(const UNIT *text, UNIT **end, int base) {
    return READ_NUMBER(text, end, base, FLAG_UNSIGNED, &WIDTH64);
}

/* 32 ビットの A_INT・A_LONG は TO_LONG を通らない: 空白と符号の後の十進の数字を、範囲を見ずに (桁あふれは 32 ビットで回って)
 * 足し、errno を 0 にする。NULL は errno を変えずに 0。A_I64 は、NULL の他は TO_I64 と同じ (範囲で止まり ERANGE)。 */
static unsigned long ADD_DIGITS(const UNIT *text) {
    const PLAIN *p = (const PLAIN *)text;
    unsigned long total = 0;
    unsigned int digit;
    int sign;
    if (text == NULL) {
        return 0;
    }
    set_errno(0);
    while (SPACE_IS(*p)) {
        ++p;
    }
    sign = *p;
    if (sign == '-' || sign == '+') {
        ++p;
    }
    for (digit = DIGIT_OF(*p); digit < 10; digit = DIGIT_OF(*++p)) {
        total = total * 10u + digit;
    }
    return sign == '-' ? 0u - total : total;
}

int A_INT(const UNIT *text) {
    return (int)ADD_DIGITS(text);
}

long A_LONG(const UNIT *text) {
    return (long)ADD_DIGITS(text);
}

long long A_I64(const UNIT *text) {
    return text == NULL ? 0 : TO_I64(text, NULL, 10);
}
