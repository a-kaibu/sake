/* 文字列をその場で書き換える関数のひな型 (bytes.h か units.h の名前で取り込む)。 */

/* 文字の順を逆にする。 */
UNIT *REV(UNIT *text) {
    UNIT *left = text;
    UNIT *right = text + LEN(text);
    while (left < right) {
        UNIT last = *--right;
        *right = *left;
        *left++ = last;
    }
    return text;
}

/* 終わりの 0 まで、多くても count 文字を c にする。 */
UNIT *NSET(UNIT *text, CHARACTER c, size_t count) {
    UNIT *at = text;
    while (count-- != 0 && *at != 0) {
        *at++ = (UNIT)c;
    }
    return text;
}

UNIT *SET(UNIT *text, CHARACTER c) {
    return NSET(text, c, (size_t)-1);
}

/* size の中で終わる文字列かを確かめる。そうでなければ空にして EINVAL。 */
static int BOUNDED_TEXT(UNIT *text, size_t size) {
    if (text == NULL) {
        refuse(EINVAL);
        return 0;
    }
    if (NLEN(text, size) >= size) {
        if (size != 0) {
            text[0] = 0;
        }
        refuse(EINVAL);
        return 0;
    }
    return 1;
}

int LWR_S(UNIT *text, size_t size) {
    if (!BOUNDED_TEXT(text, size)) {
        return EINVAL;
    }
    LWR(text);
    return 0;
}

int UPR_S(UNIT *text, size_t size) {
    if (!BOUNDED_TEXT(text, size)) {
        return EINVAL;
    }
    UPR(text);
    return 0;
}

int SET_S(UNIT *text, size_t size, CHARACTER c) {
    if (!BOUNDED_TEXT(text, size)) {
        return EINVAL;
    }
    SET(text, c);
    return 0;
}

int NSET_S(UNIT *text, size_t size, CHARACTER c, size_t count) {
    if (count == 0 && text == NULL && size == 0) {
        return 0;
    }
    if (!BOUNDED_TEXT(text, size)) {
        return EINVAL;
    }
    NSET(text, c, count);
    return 0;
}
