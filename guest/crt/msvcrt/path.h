/*
 * 道を部分に分ける関数と組み立てる関数を、単位の型ごとに作るひな型。path.c が bytes.h と units.h の名前で
 * 一度ずつ取り込む。規則は guest/crtpath.golden と guest/wcspath.golden の行。
 *
 * - LEADS(c): c が多バイトの文字の先行バイトか (16 ビットの単位の版では常に偽)。
 *
 * 先行バイトは次の単位と合わせて一つの文字として飛ばすので、道が先行バイトで終わると、Windows の msvcrt と
 * 同じく終わりの 0 の先まで読み進める (行 pages.over)。
 */

/* from の count 単位を (途中の 0 まで) 写して、0 で終える。呼び手が大きさを確かめる。 */
static void TAKE(UNIT *to, const UNIT *from, size_t count) {
    size_t at = 0;
    if (to == NULL) {
        return;
    }
    for (; at < count && from[at] != 0; at++) {
        to[at] = from[at];
    }
    to[at] = 0;
}

int SPLIT_S(const UNIT *path, UNIT *drive, size_t drives, UNIT *place, size_t places, UNIT *name, size_t names, UNIT *kind, size_t kinds) {
    UNIT *parts[PART_COUNT] = {drive, place, name, kind};
    size_t sizes[PART_COUNT] = {drives, places, names, kinds};
    const UNIT *starts[PART_COUNT];
    size_t counts[PART_COUNT];
    const UNIT *rest;
    const UNIT *after = NULL;
    const UNIT *dot = NULL;
    const UNIT *at;
    int invalid = path == NULL;
    int i;
    for (i = 0; i < PART_COUNT; i++) {
        invalid |= (parts[i] == NULL) != (sizes[i] == 0);
    }
    if (invalid) {
        for (i = 0; i < PART_COUNT; i++) {
            if (parts[i] != NULL && sizes[i] != 0) {
                parts[i][0] = 0;
            }
        }
        invalid_parameter();
        return EINVAL;
    }
    rest = path[0] != 0 && path[1] == ':' ? path + 2 : path;
    starts[DRIVE_PART] = path;
    counts[DRIVE_PART] = (size_t)(rest - path);
    for (at = rest; *at != 0; at++) {
        if (LEADS(*at)) {
            at++;
        } else if (*at == '\\' || *at == '/') {
            after = at + 1;
        } else if (*at == '.') {
            dot = at;
        }
    }
    starts[PLACE_PART] = rest;
    counts[PLACE_PART] = after == NULL ? 0 : (size_t)(after - rest);
    starts[NAME_PART] = after == NULL ? rest : after;
    if (dot == NULL || dot < starts[NAME_PART]) {
        dot = at;
    }
    counts[NAME_PART] = (size_t)(dot - starts[NAME_PART]);
    starts[KIND_PART] = dot;
    counts[KIND_PART] = (size_t)(at - dot);
    /* 前の部分から順に写し、入らない部分があれば、そこまでに写した部分も空にする。 */
    for (i = 0; i < PART_COUNT; i++) {
        if (parts[i] != NULL && sizes[i] <= counts[i]) {
            for (i = 0; i < PART_COUNT; i++) {
                if (parts[i] != NULL) {
                    parts[i][0] = 0;
                }
            }
            set_errno(ERANGE);
            return ERANGE;
        }
        TAKE(parts[i], starts[i], counts[i]);
    }
    return 0;
}

/* 文字列の終わりに先行バイトだけが残っていれば 0 にして、errno を EILSEQ にする。 */
static void TRIM(UNIT *text) {
    if (text == NULL) {
        return;
    }
    for (; *text != 0; text++) {
        if (LEADS(*text)) {
            if (text[1] == 0) {
                *text = 0;
                set_errno(EILSEQ);
                return;
            }
            text++;
        }
    }
}

/* 入れ物の大きさは _MAX_DRIVE (3) と _MAX_DIR・_MAX_FNAME・_MAX_EXT (256)。 */
void SPLIT(const UNIT *path, UNIT *drive, UNIT *place, UNIT *name, UNIT *kind) {
    if (SPLIT_S(path, drive, drive == NULL ? 0 : 3, place, place == NULL ? 0 : 256, name, name == NULL ? 0 : 256, kind, kind == NULL ? 0 : 256) == 0) {
        TRIM(drive);
        TRIM(place);
        TRIM(name);
        TRIM(kind);
    }
}

/* 終わりの 0 の分を残して、一つの単位を足す。入らなければ 0。 */
static int APPEND_UNIT(UNIT *path, size_t size, size_t *count, UNIT unit) {
    if (*count + 1 >= size) {
        return 0;
    }
    path[(*count)++] = unit;
    return 1;
}

static int APPEND_TEXT(UNIT *path, size_t size, size_t *count, const UNIT *text) {
    for (; *text != 0; text++) {
        if (!APPEND_UNIT(path, size, count, *text)) {
            return 0;
        }
    }
    return 1;
}

/* 文字列の終わりの文字が区切りか。二バイトの文字の後ろのバイトは区切りではない。 */
static int ENDS_APART(const UNIT *text) {
    int apart = 0;
    for (; *text != 0; text++) {
        if (LEADS(*text) && text[1] != 0) {
            text++;
            apart = 0;
        } else {
            apart = *text == '\\' || *text == '/';
        }
    }
    return apart;
}

/* 組み立てる。入りきらなければ 0。 */
static int COMPOSE(UNIT *path, size_t size, const UNIT *drive, const UNIT *place, const UNIT *name, const UNIT *kind) {
    size_t count = 0;
    if (drive != NULL && drive[0] != 0) {
        if (!APPEND_UNIT(path, size, &count, drive[0]) || !APPEND_UNIT(path, size, &count, ':')) {
            return 0;
        }
    }
    if (place != NULL && place[0] != 0) {
        if (!APPEND_TEXT(path, size, &count, place) || (!ENDS_APART(place) && !APPEND_UNIT(path, size, &count, '\\'))) {
            return 0;
        }
    }
    if (name != NULL && !APPEND_TEXT(path, size, &count, name)) {
        return 0;
    }
    if (kind != NULL && kind[0] != 0) {
        if ((kind[0] != '.' && !APPEND_UNIT(path, size, &count, '.')) || !APPEND_TEXT(path, size, &count, kind)) {
            return 0;
        }
    }
    path[count] = 0;
    return 1;
}

int MAKE_S(UNIT *path, size_t size, const UNIT *drive, const UNIT *place, const UNIT *name, const UNIT *kind) {
    if (path == NULL || size == 0) {
        invalid_parameter();
        return EINVAL;
    }
    if (!COMPOSE(path, size, drive, place, name, kind)) {
        path[0] = 0;
        refuse(ERANGE);
        return ERANGE;
    }
    return 0;
}

void MAKE(UNIT *path, const UNIT *drive, const UNIT *place, const UNIT *name, const UNIT *kind) {
    if (path == NULL) {
        invalid_parameter();
        return;
    }
    /* 大きさを限らないので、必ず入る。 */
    (void)COMPOSE(path, UNLIMITED, drive, place, name, kind);
}
