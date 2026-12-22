/*
 * 大きさを受け取る関数の、単位の型ごとの証明の本体。msvcrt.c が msvcrt/bytes.h と msvcrt/units.h の名前で text.h の後に一度ずつ取り込む。
 *
 * 入れ物は 4 単位で、渡す大きさは 4 まで。大きさより先の単位はどの答えでも変わらない。
 */

/* 任意の中身の入れ物。 */
static void PROVES(fill)(UNIT *place, UNIT *before, size_t count) {
    size_t at;
    for (at = 0; at < count; at++) {
        before[at] = (UNIT)nondet_dword();
        place[at] = before[at];
    }
}

/* 入れ物の at から足した後の中身と答え。count が WHOLE なら終わりの 0 まで、UNLIMITED なら入るだけ。 */
static void PROVES(appended)(const UNIT *place, const UNIT *before, size_t size, size_t head, const UNIT *more, size_t length, size_t count, int answer) {
    size_t taken = count < length ? count : length;
    int fits = head + taken < size;
    size_t at;
    if (!fits && count != UNLIMITED) {
        __CPROVER_assert(answer == ERANGE && invalid_calls == 1 && data.error == ERANGE && place[0] == 0, "入らなければ空の列と、一度の知らせ");
    } else {
        size_t end = fits ? head + taken : size - 1;
        __CPROVER_assert(answer == (fits ? 0 : STRUNCATE) && invalid_calls == 0 && data.error == 99, "入れば 0、切れば STRUNCATE。errno は変えない");
        for (at = 0; at < end; at++) {
            __CPROVER_assert(place[at] == (at < head ? before[at] : more[at - head]), "前の列の後に足す");
        }
        __CPROVER_assert(place[end] == 0, "必ず終わりの 0 を置く");
    }
    for (at = size; at < 4; at++) {
        __CPROVER_assert(place[at] == before[at], "大きさより先は変えない");
    }
}

/* 0 から 4 か、終わりまで写す二つの数。 */
static size_t PROVES(any_count)(void) {
    size_t count = nondet_size();
    __CPROVER_assume(count <= 4 || count == WHOLE || count == UNLIMITED);
    return count;
}

static void PROVES(safe_copies)(void) {
    UNIT place[4];
    UNIT before[4];
    UNIT more[4];
    size_t length = PROVES(any)(more, 3);
    size_t size = nondet_size();
    size_t count = PROVES(any_count)();
    int answer;
    __CPROVER_assume(size >= 1 && size <= 4);
    PROVES(fill)(place, before, 4);
    data.error = 99;
    invalid_calls = 0;
    answer = count == WHOLE ? CPY_S(place, size, more) : NCPY_S(place, size, more, count);
    PROVES(appended)(place, before, size, 0, more, length, count, answer);
}

static void PROVES(safe_appends)(void) {
    UNIT place[4];
    UNIT before[4];
    UNIT more[4];
    size_t length = PROVES(any)(more, 3);
    size_t size = nondet_size();
    size_t count = PROVES(any_count)();
    size_t head = 0;
    int answer;
    __CPROVER_assume(size >= 1 && size <= 4);
    PROVES(fill)(place, before, 4);
    while (head < size && before[head] != 0) {
        head++;
    }
    data.error = 99;
    invalid_calls = 0;
    answer = count == WHOLE ? CAT_S(place, size, more) : NCAT_S(place, size, more, count);
    if (head == size) {
        __CPROVER_assert(answer == EINVAL && invalid_calls == 1 && data.error == EINVAL && place[0] == 0, "大きさの中に終わりの 0 が無い");
    } else {
        PROVES(appended)(place, before, size, head, more, length, count, answer);
    }
}

/* TOK_S は、続きの位置を呼ぶ側に置く TOK。 */
static void PROVES(safe_tokens)(void) {
    UNIT text[4];
    UNIT same[4];
    UNIT set[2];
    UNIT *next = NULL;
    size_t length = PROVES(any)(text, 3);
    size_t call;
    size_t at;
    PROVES(any)(set, 1);
    for (at = 0; at <= length; at++) {
        same[at] = text[at];
    }
    for (call = 0; call < 2; call++) {
        const UNIT *got = TOK_S(call == 0 ? text : NULL, set, &next);
        const UNIT *wanted = TOK(call == 0 ? same : NULL, set);
        __CPROVER_assert(got == NULL ? wanted == NULL : got - text == wanted - same, "TOK と同じ語");
        __CPROVER_assert(next >= text && next <= text + length, "続きは列の中");
    }
    for (at = 0; at <= length; at++) {
        __CPROVER_assert(text[at] == same[at], "TOK と同じ所を 0 にする");
    }
}

static void PROVES(safe_refuses)(void) {
    UNIT place[2];
    UNIT text[2];
    UNIT *next = NULL;
    size_t count = nondet_size();
    size_t size = nondet_size();
    int base = nondet_int();
    PROVES(any)(text, 1);
    __CPROVER_assert(NCPY_S(NULL, 0, text, 0) == 0 && NCAT_S(NULL, 0, NULL, 0) == 0, "入れ物も数も無ければ 0");
    __CPROVER_assume(count != 0);
    REFUSED(CPY_S(NULL, size, text) == EINVAL);
    REFUSED(CAT_S(place, 0, text) == EINVAL);
    REFUSED(NCPY_S(place, 0, text, count) == EINVAL);
    REFUSED(NCAT_S(NULL, size, text, count) == EINVAL);
    place[0] = 'x';
    REFUSED(NCPY_S(place, 2, NULL, count) == EINVAL && place[0] == 0);
    REFUSED(NCAT_S(place, 2, NULL, count) == EINVAL && place[0] == 0);
    __CPROVER_assert(NCPY_S(place, 2, NULL, 0) == 0 && place[0] == 0, "数が 0 なら元を見ない");
    REFUSED(TOK_S(text, set_of_none, NULL) == NULL);
    REFUSED(TOK_S(text, NULL, &next) == NULL);
    REFUSED(TOK_S(NULL, set_of_none, &next) == NULL);
    REFUSED(ITO_S(1, NULL, size, 10) == EINVAL);
    REFUSED(UI64TO_S(1, place, 0, base) == EINVAL);
    REFUSED_AS(ERANGE, ITO_S(1, place, 1, base) == ERANGE && place[0] == 0);
    __CPROVER_assume(base < 2 || base > 36);
    REFUSED(ULTO_S(1, place, 2, base) == EINVAL && place[0] == 0);
}

/* 入る大きさなら大きさを受け取らない関数と同じ字を書き、入らなければ空の列にする。大きさ 63 までの値、2 から 36 の基数、8 までの大きさ。 */
static void PROVES(safe_writes)(void) {
    UNIT text[8];
    UNIT wanted[8];
    unsigned int value = nondet_dword();
    int negative = nondet_int() != 0;
    int base = nondet_int();
    size_t size = nondet_size();
    size_t length = 0;
    size_t at;
    int answer;
    __CPROVER_assume(value < 64 && !(negative && value == 0) && (negative ? base == 10 : base >= 2 && base <= 36) && size >= 1 && size <= 8);
    PROVES(fill)(text, wanted, 8);
    I64TO(negative ? -(long long)value : (long long)value, wanted, base);
    while (wanted[length] != 0) {
        length++;
    }
    invalid_calls = 0;
    data.error = 99;
    if (nondet_int()) {
        answer = ITO_S(negative ? -(int)value : (int)value, text, size, base);
    } else if (negative || nondet_int()) {
        answer = I64TO_S(negative ? -(long long)value : (long long)value, text, size, base);
    } else {
        answer = nondet_int() ? ULTO_S(value, text, size, base) : UI64TO_S(value, text, size, base);
    }
    if (length < size) {
        __CPROVER_assert(answer == 0 && invalid_calls == 0 && data.error == 99, "入れば 0");
        for (at = 0; at <= length; at++) {
            __CPROVER_assert(text[at] == wanted[at], "同じ字");
        }
    } else {
        __CPROVER_assert(answer == ERANGE && invalid_calls == 1 && data.error == ERANGE && text[0] == 0, "入らなければ空の列");
    }
}
