/*
 * 単位の型ごとの証明の本体。msvcrt.c が msvcrt/bytes.h と msvcrt/units.h の名前で一度ずつ取り込む。PROVES(名前) は型ごとの関数の名前。
 *
 * 任意の文字列は長さ 3 まで、集合と探す列は 2 まで。答えは、番号ごとの定義 (その番号より前に無く、その番号にある) と比べる。
 */

/* 終わりの 0 の前に 0 の無い、長さが most までの任意の文字列を置き、長さを返す。 */
static size_t PROVES(any)(UNIT *text, size_t most) {
    size_t length = nondet_size();
    size_t at;
    __CPROVER_assume(length <= most);
    for (at = 0; at < length; at++) {
        text[at] = (UNIT)nondet_dword();
        __CPROVER_assume(text[at] != 0);
    }
    text[length] = 0;
    return length;
}

/* 集合 (長さ count) にあるか。 */
static int PROVES(has)(const UNIT *set, size_t count, UNIT unit) {
    size_t at;
    for (at = 0; at < count; at++) {
        if (set[at] == unit) {
            return 1;
        }
    }
    return 0;
}

static void PROVES(spans)(void) {
    UNIT text[4];
    UNIT set[3];
    size_t length = PROVES(any)(text, 3);
    size_t count = PROVES(any)(set, 2);
    size_t in = SPN(text, set);
    size_t out = CSPN(text, set);
    size_t most = nondet_size();
    size_t at;
    const UNIT *found = PBRK(text, set);
    __CPROVER_assert(in <= length && out <= length, "長さを越えない");
    for (at = 0; at < length; at++) {
        __CPROVER_assert(!(at < in) || PROVES(has)(set, count, text[at]), "SPN の前は全て集合にある");
        __CPROVER_assert(!(at < out) || !PROVES(has)(set, count, text[at]), "CSPN の前は全て集合に無い");
    }
    __CPROVER_assert(in == length || !PROVES(has)(set, count, text[in]), "SPN は集合に無い単位で止まる");
    __CPROVER_assert(out == length || PROVES(has)(set, count, text[out]), "CSPN は集合にある単位で止まる");
    __CPROVER_assert(found == (out == length ? NULL : text + out), "PBRK は CSPN の止まった番地");
    __CPROVER_assert(LEN(text) == length && NLEN(text, most) == (most < length ? most : length), "LEN と NLEN");
    __CPROVER_assert(NLEN(NULL, 0) == 0, "数が 0 なら番地に触れない");
}

/* text の at に part が続くか。 */
static int PROVES(starts)(const UNIT *text, size_t length, size_t at, const UNIT *part, size_t count) {
    size_t i;
    if (at + count > length) {
        return 0;
    }
    for (i = 0; i < count; i++) {
        if (text[at + i] != part[i]) {
            return 0;
        }
    }
    return 1;
}

static void PROVES(finds)(void) {
    UNIT text[4];
    UNIT part[3];
    size_t length = PROVES(any)(text, 3);
    size_t count = PROVES(any)(part, 2);
    CHARACTER wanted = (CHARACTER)nondet_dword();
    const UNIT *first = CHR(text, wanted);
    const UNIT *last = RCHR(text, wanted);
    const UNIT *found = STR(text, part);
    size_t at;
    int any_unit = 0;
    int any_part = 0;
    for (at = 0; at <= length; at++) {
        if (text[at] == (UNIT)wanted) {
            any_unit = 1;
            __CPROVER_assert(first != NULL && first <= text + at && last != NULL && last >= text + at, "CHR は最初、RCHR は最後");
        }
        if (PROVES(starts)(text, length, at, part, count)) {
            any_part = 1;
            __CPROVER_assert(found != NULL && found <= text + at, "STR は最初に続く所");
        }
    }
    __CPROVER_assert(any_unit ? *first == (UNIT)wanted && *last == (UNIT)wanted : first == NULL && last == NULL, "終わりの 0 も探す。無ければ NULL");
    __CPROVER_assert(any_part ? PROVES(starts)(text, length, (size_t)(found - text), part, count) : found == NULL, "STR の答えに part が続く");
}

/* 小文字にするか (folded) を選んで、最大 n 単位を番号ごとに比べた、最初に違う組。違いが無ければ 0 と 0。 */
static void PROVES(differ)(const UNIT *a, const UNIT *b, size_t n, int folded, int *x, int *y) {
    size_t at;
    *x = 0;
    *y = 0;
    for (at = 0; at < n; at++) {
        int left = (PLAIN)a[at];
        int right = (PLAIN)b[at];
        if (folded) {
            left += left >= 'A' && left <= 'Z' ? 0x20 : 0;
            right += right >= 'A' && right <= 'Z' ? 0x20 : 0;
        }
        if (left != right) {
            *x = left;
            *y = right;
            return;
        }
        if (left == 0) {
            return;
        }
    }
}

static void PROVES(compares)(void) {
    UNIT a[4];
    UNIT b[4];
    size_t n = nondet_size();
    int x;
    int y;
    PROVES(any)(a, 3);
    PROVES(any)(b, 3);
    __CPROVER_assume(n <= 4);
    PROVES(differ)(a, b, 4, 0, &x, &y);
    __CPROVER_assert(CMP(a, b) == SIGN_OF(x, y), "CMP は最初に違う単位の大小");
    PROVES(differ)(a, b, n, 0, &x, &y);
    __CPROVER_assert(NCMP(a, b, n) == x - y, "NCMP は n 単位までの差");
    PROVES(differ)(a, b, 4, 1, &x, &y);
    __CPROVER_assert(ICMP(a, b) == APART(x, y), "ICMP は ASCII の小文字にして比べる");
    PROVES(differ)(a, b, n, 1, &x, &y);
    __CPROVER_assert(NICMP(a, b, n) == APART(x, y), "NICMP は n 単位まで");
}

static void PROVES(copies)(void) {
    UNIT start[3];
    UNIT more[4];
    UNIT place[8];
    UNIT before[8];
    size_t head = PROVES(any)(start, 2);
    size_t length = PROVES(any)(more, 3);
    size_t n = nondet_size();
    size_t taken;
    size_t at;
    UNIT *copy;
    __CPROVER_assume(n <= 4);
    taken = n < length ? n : length;
    for (at = 0; at < 8; at++) {
        before[at] = (UNIT)nondet_dword();
        place[at] = before[at];
    }
    __CPROVER_assert(CPY(place, start) == place, "写し先を返す");
    for (at = 0; at < 8; at++) {
        __CPROVER_assert(place[at] == (at <= head ? start[at] : before[at]), "CPY は終わりの 0 まで写し、先は変えない");
        before[at] = place[at];
    }
    __CPROVER_assert(NCAT(place, more, n) == place, "写し先を返す");
    for (at = 0; at < 8; at++) {
        UNIT wanted = at < head || at > head + taken ? before[at] : (at < head + taken ? more[at - head] : 0);
        __CPROVER_assert(place[at] == wanted, "NCAT は n 単位までと終わりの 0 を足す");
    }
    CPY(place, start);
    __CPROVER_assert(CAT(place, more) == place, "写し先を返す");
    for (at = 0; at <= head + length; at++) {
        __CPROVER_assert(place[at] == (at < head ? start[at] : more[at - head]), "CAT は終わりの 0 まで足す");
    }
    for (at = 0; at < 8; at++) {
        before[at] = place[at];
    }
    __CPROVER_assert(NCPY(place, more, n) == place, "写し先を返す");
    for (at = 0; at < 8; at++) {
        __CPROVER_assert(place[at] == (at >= n ? before[at] : (at < length ? more[at] : 0)), "NCPY は丁度 n 単位を書き、足りない所は 0");
    }
    copy = DUP(more);
    for (at = 0; copy != NULL && at <= length; at++) {
        __CPROVER_assert(copy != more && copy[at] == more[at], "DUP は別の番地の同じ列");
    }
    __CPROVER_assert(NCAT(NULL, NULL, 0) == NULL && NCPY(NULL, NULL, 0) == NULL && DUP(NULL) == NULL, "番地に触れない");
}

/* 区切りを挟んだ任意の列から、最初と次の語を取る。 */
static void PROVES(tokens)(void) {
    UNIT text[4];
    UNIT kept[4];
    UNIT set[2];
    size_t length = PROVES(any)(text, 3);
    size_t count = PROVES(any)(set, 1);
    size_t from = 0;
    size_t call;
    size_t at;
    for (at = 0; at < 4; at++) {
        kept[at] = at <= length ? text[at] : 0;
    }
    for (call = 0; call < 3; call++) {
        size_t start = from;
        size_t end;
        UNIT *got = TOK(call == 0 ? text : NULL, set);
        while (start < length && PROVES(has)(set, count, kept[start])) {
            start++;
        }
        end = start;
        while (end < length && !PROVES(has)(set, count, kept[end])) {
            end++;
        }
        if (start == length) {
            __CPROVER_assert(got == NULL, "語が残っていなければ NULL");
            from = length;
        } else {
            __CPROVER_assert(got == text + start && got[end - start] == 0, "区切りを飛ばした語の先頭を返し、次の区切りを 0 にする");
            for (at = start; at < end; at++) {
                __CPROVER_assert(text[at] == kept[at], "語の中は変えない");
            }
            from = end < length ? end + 1 : length;
        }
    }
}

static void PROVES(folds)(void) {
    UNIT text[4];
    UNIT kept[4];
    size_t length = PROVES(any)(text, 3);
    int up = nondet_int();
    size_t at;
    for (at = 0; at < 4; at++) {
        kept[at] = at <= length ? text[at] : 0;
    }
    __CPROVER_assert((up ? UPR(text) : LWR(text)) == text, "渡した列を返す");
    for (at = 0; at <= length; at++) {
        int unit = (PLAIN)kept[at];
        int from = up ? 'a' : 'A';
        int wanted = unit >= from && unit < from + 26 ? unit ^ 0x20 : unit;
        __CPROVER_assert((PLAIN)text[at] == wanted, "ASCII の英字だけを写す");
    }
}

/* 引数の誤りの答え。 */
static void PROVES(refuses)(void) {
    UNIT text[2];
    UNIT *end = NULL;
    int base = nondet_int();
    PROVES(any)(text, 1);
    REFUSED(ICMP(nondet_int() ? NULL : text, NULL) == NOT_COMPARED);
    REFUSED(ICMP(NULL, text) == NOT_COMPARED);
    REFUSED(NICMP(NULL, text, 1) == NOT_COMPARED);
    REFUSED(NICMP(text, NULL, 1) == NOT_COMPARED);
    REFUSED(LWR(NULL) == NULL);
    REFUSED(UPR(NULL) == NULL);
    REFUSED(TO_LONG(NULL, NULL, 10) == 0);
    REFUSED(TO_UI64(NULL, NULL, 10) == 0);
    __CPROVER_assume(base < 0 || base == 1 || base > 36);
    REFUSED(TO_ULONG(text, &end, base) == 0 && end == text);
    end = NULL;
    REFUSED(TO_I64(text, &end, base) == 0 && end == text);
    data.error = 99;
    __CPROVER_assert(A_INT(NULL) == 0 && A_LONG(NULL) == 0 && A_I64(NULL) == 0 && data.error == 99, "NULL の A_INT は errno を変えずに 0");
}

/* 任意の列 (長さ length) を基数 base で読む値と、終わりの位置 (*stop)。空白・符号・0x の後の数字の並びを番号ごとに足す。 */
static unsigned int PROVES(reading)(const UNIT *text, size_t length, int base, size_t *stop) {
    size_t at = 0;
    size_t first;
    int negative;
    unsigned int value = 0;
    unsigned int radix = (unsigned int)base;
    while (at < length && SPACE_IS((PLAIN)text[at])) {
        at++;
    }
    negative = text[at] == '-';
    at += negative || text[at] == '+' ? 1u : 0u;
    if (DIGIT_OF((PLAIN)text[at]) == 0 && (text[at + 1] == 'x' || text[at + 1] == 'X') && (base == 0 || base == 16)) {
        radix = 16;
        at += 2;
    } else if (base == 0) {
        radix = DIGIT_OF((PLAIN)text[at]) == 0 ? 8 : 10;
    }
    first = at;
    while (at < length && DIGIT_OF((PLAIN)text[at]) < radix) {
        value = value * radix + DIGIT_OF((PLAIN)text[at]);
        at++;
    }
    *stop = at == first ? 0 : at;
    return negative ? 0u - value : value;
}

/* 0 か、2 から 36 の任意の基数。16 ビットの単位では (同じひな型なので) 0・2・8・10・16・36 だけ。 */
static int PROVES(any_base)(void) {
    int base = nondet_int();
    __CPROVER_assume(base == 0 || (base >= 2 && base <= 36));
    __CPROVER_assume(sizeof(UNIT) == 1 || base == 0 || base == 2 || base == 8 || base == 10 || base == 16 || base == 36);
    return base;
}

static void PROVES(reads)(void) {
    UNIT text[4];
    size_t length = PROVES(any)(text, 3);
    int base = PROVES(any_base)();
    size_t stop;
    unsigned int value = PROVES(reading)(text, length, base, &stop);
    UNIT *end = NULL;
    data.error = nondet_int();
    if (nondet_int()) {
        __CPROVER_assert((unsigned int)TO_LONG(text, &end, base) == value, "値");
    } else {
        __CPROVER_assert(TO_ULONG(text, &end, base) == value, "符号なしも同じ");
    }
    __CPROVER_assert(end == text + stop && data.error == 0, "数字の終わり。errno は 0");
}

static void PROVES(reads_far)(void) {
    UNIT text[4];
    size_t length = PROVES(any)(text, 3);
    int base = PROVES(any_base)();
    size_t stop;
    unsigned int value = PROVES(reading)(text, length, base, &stop);
    int kept = nondet_int();
    UNIT *end = NULL;
    data.error = kept;
    if (nondet_int()) {
        __CPROVER_assert(TO_I64(text, &end, base) == (long long)(int)value, "値");
    } else {
        __CPROVER_assert(TO_UI64(text, &end, base) == (u64)(long long)(int)value, "符号なしも同じ");
    }
    __CPROVER_assert(end == text + stop && data.error == kept, "数字の終わり。errno は変えない");
}

static void PROVES(reads_ten)(void) {
    UNIT text[4];
    size_t length = PROVES(any)(text, 3);
    size_t stop;
    unsigned int value = PROVES(reading)(text, length, 10, &stop);
    int kept = nondet_int();
    data.error = kept;
    __CPROVER_assert(A_I64(text) == (long long)(int)value && data.error == kept, "A_I64 は基数 10 の TO_I64");
    __CPROVER_assert((unsigned int)A_INT(text) == value && data.error == 0, "A_INT は回るまでは TO_LONG と同じ値");
    data.error = kept;
    __CPROVER_assert((unsigned int)A_LONG(text) == value && data.error == 0, "A_LONG は A_INT と同じ");
}

/* 大きさ 63 までの任意の値を、2 から 37 の任意の基数で書いたものを、読み戻して比べる。 */
static void PROVES(writes)(void) {
    UNIT text[12];
    unsigned int size = nondet_dword();
    int negative = nondet_int() != 0;
    int base = nondet_int();
    int value = negative ? (int)(0u - size) : (int)size;
    int which = nondet_int();
    unsigned int back = 0;
    size_t at = 0;
    UNIT *got;
    __CPROVER_assume(size < 64 && !(negative && size == 0) && (negative ? base == 10 : base >= 2 && base <= 37));
    if (which == 0) {
        got = ITO(value, text, base);
    } else if (which == 1) {
        got = LTO(value, text, base);
    } else if (which == 2) {
        got = I64TO(value, text, base);
    } else {
        __CPROVER_assume(!negative);
        got = which == 3 ? ULTO(size, text, base) : UI64TO(size, text, base);
    }
    __CPROVER_assert(got == text, "書き先を返す");
    __CPROVER_assert((text[0] == '-') == negative, "負の符号は基数 10 の負の値だけ");
    at += negative ? 1u : 0u;
    __CPROVER_assert(text[at] != '0' || text[at + 1] == 0, "先頭に余分な 0 が無い");
    do {
        unsigned int digit = text[at] <= '9' ? (unsigned int)text[at] - '0' : (unsigned int)text[at] - 'a' + 10;
        __CPROVER_assert(digit < (unsigned int)base, "基数より小さい数字");
        back = back * (unsigned int)base + digit;
        at++;
    } while (at < 11 && text[at] != 0);
    __CPROVER_assert(back == size && text[at] == 0, "読み戻すと同じ値");
}
