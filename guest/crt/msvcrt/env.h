/*
 * 環境の表を読み書きする関数を、単位の型ごとに作るひな型。env.c が bytes.h と units.h の名前で一度ずつ取り込む。
 * 規則は guest/crtenv.golden の行。
 *
 * - TABLE・INITIAL: 環境の表と、起動の時の表 (起動の時の表と文字列は、呼び手が指したままなので返さない)。
 */

/* 起動の時の表にある文字列か。 */
static int INITIALLY(const UNIT *entry) {
    UNIT **at;
    for (at = INITIAL; at != NULL && *at != NULL; at++) {
        if (*at == entry) {
            return 1;
        }
    }
    return 0;
}

/* 表の中の、name の始めの n 単位を名前に持つ項目の番号。無ければ項目の数。 */
static size_t PLACE_OF(UNIT **table, const UNIT *name, size_t n) {
    size_t at;
    for (at = 0; table[at] != NULL; at++) {
        size_t i = 0;
        while (i < n && FOLD(table[at][i]) == FOLD(name[i])) {
            i++;
        }
        if (i == n && table[at][n] == '=') {
            break;
        }
    }
    return at;
}

/* 名前 name の値。表が無いか、変数が無ければ NULL。 */
static UNIT *VALUE_OF(UNIT **table, const UNIT *name) {
    size_t n;
    size_t at;
    if (name == NULL || table == NULL) {
        return NULL;
    }
    n = LEN(name);
    at = PLACE_OF(table, name, n);
    return table[at] == NULL ? NULL : table[at] + n + 1;
}

/* 単位の列の写し。取れなければ NULL。 */
static UNIT *COPY(const UNIT *text) {
    size_t bytes = (LEN(text) + 1) * sizeof(UNIT);
    UNIT *to = (UNIT *)allocate(bytes);
    if (to != NULL) {
        memcpy(to, text, bytes);
    }
    return to;
}

/* 「名前=値」の entry を表へ入れる (値が空なら名前の項目を消す)。表を広げられなければ 0。 */
static int STORE(UNIT ***table, const UNIT *entry) {
    size_t n = (size_t)(CHR(entry, '=') - entry);
    int removing = entry[n + 1] == 0;
    size_t at = PLACE_OF(*table, entry, n);
    size_t count = at;
    UNIT **old = *table;
    UNIT **made;
    UNIT *held = NULL;
    size_t i;
    while (old[count] != NULL) {
        count++;
    }
    if (!removing) {
        held = COPY(entry);
        if (held == NULL) {
            return 0;
        }
    }
    if (at == count && removing) {
        return 1;
    }
    made = (UNIT **)allocate((count + 2) * sizeof(UNIT *));
    if (made == NULL) {
        free(held);
        return 0;
    }
    for (i = 0; i <= count; i++) {
        made[i] = old[i];
    }
    if (at != count && !INITIALLY(old[at])) {
        free(old[at]);
    }
    if (removing) {
        for (i = at; i < count; i++) {
            made[i] = made[i + 1];
        }
    } else {
        made[at] = held;
        if (at == count) {
            made[count + 1] = NULL;
        }
    }
    if (old != INITIAL) {
        free(old);
    }
    *table = made;
    return 1;
}

/* 大きさを確かめて値を写す getenv_s の本体。 */
static int VALUE_INTO(size_t *length, UNIT *to, size_t size, const UNIT *name, UNIT **table) {
    const UNIT *value;
    size_t units;
    value = VALUE_OF(table, name);
    if (value == NULL) {
        return 0;
    }
    units = LEN(value) + 1;
    *length = units;
    if (size == 0) {
        return 0;
    }
    if (units > size) {
        return ERANGE;
    }
    memcpy(to, value, units * sizeof(UNIT));
    return 0;
}

/* 引数を確かめる。読めなければ知らせて 0。 */
static int CHECKED_ROOM(size_t *length, UNIT *to, size_t size) {
    if (length != NULL) {
        *length = 0;
    }
    if (length == NULL || (to == NULL) != (size == 0)) {
        invalid_parameter();
        return 0;
    }
    if (to != NULL) {
        to[0] = 0;
    }
    return 1;
}

/* 「名前=値」の形にした写し。取れなければ NULL。 */
static UNIT *PAIRED(const UNIT *name, const UNIT *value) {
    size_t head = LEN(name);
    size_t tail = LEN(value);
    UNIT *made = (UNIT *)allocate((head + tail + 2) * sizeof(UNIT));
    if (made != NULL) {
        memcpy(made, name, head * sizeof(UNIT));
        made[head] = '=';
        memcpy(made + head + 1, value, (tail + 1) * sizeof(UNIT));
    }
    return made;
}
