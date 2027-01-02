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

/* _strset_s と _strnset_s の書き方 (実機): 確かめずに前から c を書き、器 (size) の中で終わりの 0 に届かなければ
 * そこで打ち切って空にし、EINVAL。count 文字を書いた後は、終わりの 0 を探すだけ。 */
static int FILLED(UNIT *text, size_t size, CHARACTER c, size_t count) {
    size_t left = size;
    UNIT *at = text;
    if (text == NULL || size == 0) {
        refuse(EINVAL);
        return EINVAL;
    }
    while (*at != 0 && count != 0 && --left != 0) {
        *at++ = (UNIT)c;
        count--;
    }
    if (count == 0) {
        while (*at != 0 && --left != 0) {
            at++;
        }
    }
    if (left == 0) {
        text[0] = 0;
        refuse(EINVAL);
        return EINVAL;
    }
    return 0;
}

/* _strlwr_s と _strupr_s は、器の中で終わらない文字列を (size が 0 でも) 先頭を 0 にするだけで断る。 */
static int BOUNDED_TEXT(UNIT *text, size_t size) {
    if (text == NULL) {
        refuse(EINVAL);
        return 0;
    }
    if (NLEN(text, size) >= size) {
        text[0] = 0;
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
    return FILLED(text, size, c, (size_t)-1);
}

int NSET_S(UNIT *text, size_t size, CHARACTER c, size_t count) {
    if (count == 0 && text == NULL && size == 0) {
        return 0;
    }
    return FILLED(text, size, c, count);
}
