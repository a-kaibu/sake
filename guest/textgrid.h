/*
 * 文字列の関数 (msvcrt.dll) を、短い文字列の全ての組で呼ぶ部品。guest/crttext.c がバイト、guest/wcstext.c が 16 ビットの単位で取り込む。
 * 取り込む側が UNIT (単位の型)、HIGH (ASCII でない単位)、CAT など (関数) を定める。
 *
 * - find.<列>.<集合>: 字 `a` `b` `c` の長さ 0 から 3 の列と、長さ 0 から 2 の集合の、SPN・CSPN・PBRK・STR の答え (位置。`-` は NULL)。
 * - chr.<列>: `a` `b` `c` と終わりの 0 を CHR と RCHR で探した位置。
 * - cmp.<左>.<右>: 字 `a` `A` `b` HIGH (`h` と書く) の長さ 0 から 2 の組の、CMP・ICMP・NCMP (1・2 字)・NICMP (0・1・2 字) の答え。
 * - cat.*・ncat.*・ncpy.*: 書いた後の置き場所の 8 単位 (初めは `#`、0 は `.`)。戻り値が置き場所でなければ `!`。
 * - tok.<列>.<集合>: 続けて呼んだ TOK の答え。
 * - low・up: LWR と UPR で変わる単位と、変わった後の単位。len・nlen・dup。
 */

/* 字 `units` の、短い順の `at` 番目の列。 */
static void nth(UNIT *text, DWORD at, const UNIT *units, DWORD count) {
    DWORD size = 1, length = 0, place;
    while (at >= size) {
        at -= size;
        size *= count;
        length++;
    }
    text[length] = 0;
    for (place = length; place != 0; place--) {
        text[place - 1] = units[at % count];
        at /= count;
    }
}

static void add_unit(UNIT unit) {
    add(unit == HIGH ? 'h' : (char)unit);
}

static void add_units(const UNIT *text) {
    while (*text != 0) {
        add_unit(*text++);
    }
}

static void add_place(const UNIT *found, const UNIT *base) {
    if (found == NULL) {
        add('-');
    } else {
        add_number((DWORD)(found - base));
    }
}

static void add_value(int value) {
    add(' ');
    if (value < 0) {
        add('-');
        value = -value;
    }
    add_number((DWORD)value);
}

static void searches(void) {
    static const UNIT letters[3] = {'a', 'b', 'c'};
    UNIT text[8], set[8];
    DWORD left, right;
    for (left = 0; left < 40; left++) {
        nth(text, left, letters, 3);
        add_text("chr.");
        add_units(text);
        add('=');
        for (right = 0; right < 4; right++) {
            int wanted = right == 3 ? 0 : (int)letters[right];
            add_place(CHR(text, (UNIT)wanted), text);
            add_place(RCHR(text, (UNIT)wanted), text);
        }
        finish();
        for (right = 0; right < 13; right++) {
            nth(set, right, letters, 3);
            add_text("find.");
            add_units(text);
            add('.');
            add_units(set);
            add('=');
            add_number(SPN(text, set));
            add_number(CSPN(text, set));
            add_place(PBRK(text, set), text);
            add_place(STR(text, set), text);
            finish();
        }
    }
}

static void compares(void) {
    static const UNIT letters[4] = {'a', 'A', 'b', HIGH};
    UNIT a[8], b[8];
    DWORD left, right;
    for (left = 0; left < 21; left++) {
        for (right = 0; right < 21; right++) {
            nth(a, left, letters, 4);
            nth(b, right, letters, 4);
            add_text("cmp.");
            add_units(a);
            add('.');
            add_units(b);
            add('=');
            add_value(CMP(a, b));
            add_value(ICMP(a, b));
            add_value(NCMP(a, b, 1));
            add_value(NCMP(a, b, 2));
            add_value(NICMP(a, b, 0));
            add_value(NICMP(a, b, 1));
            add_value(NICMP(a, b, 2));
            finish();
        }
    }
}

static UNIT place[8];

static void fresh(const UNIT *start) {
    DWORD at;
    for (at = 0; at < 8; at++) {
        place[at] = '#';
    }
    for (at = 0; start != NULL; at++) {
        place[at] = start[at];
        if (start[at] == 0) {
            break;
        }
    }
}

static void show(const UNIT *got) {
    DWORD at;
    add('=');
    for (at = 0; at < 8; at++) {
        add(place[at] == 0 ? '.' : (char)place[at]);
    }
    if (got != place) {
        add('!');
    }
    finish();
}

static void copies(void) {
    static const UNIT letters[1] = {'x'}, others[1] = {'y'};
    UNIT start[8], more[8];
    DWORD left, right, count;
    for (left = 0; left < 3; left++) {
        for (right = 0; right < 4; right++) {
            nth(start, left, letters, 1);
            nth(more, right, others, 1);
            fresh(start);
            add_text("cat.");
            add_number(left);
            add_number(right);
            show(CAT(place, more));
            fresh(NULL);
            add_text("cpy.");
            add_number(right);
            show(CPY(place, more));
            for (count = 0; count < 5; count++) {
                fresh(start);
                add_text("ncat.");
                add_number(left);
                add_number(right);
                add_number(count);
                show(NCAT(place, more, count));
                fresh(NULL);
                add_text("ncpy.");
                add_number(right);
                add_number(count);
                show(NCPY(place, more, count));
                add_text("nlen.");
                add_number(right);
                add_number(count);
                add('=');
                add_number(NLEN(more, count));
                finish();
            }
        }
    }
}

static void tokens(void) {
    static const UNIT letters[3] = {'a', 'b', 'c'};
    UNIT text[8], set[8];
    DWORD left, right, calls;
    for (left = 0; left < 40; left++) {
        for (right = 0; right < 13; right++) {
            UNIT *got;
            nth(text, left, letters, 3);
            nth(set, right, letters, 3);
            add_text("tok.");
            add_units(text);
            add('.');
            add_units(set);
            add('=');
            got = TOK(text, set);
            for (calls = 0; calls < 4 && got != NULL; calls++) {
                add_place(got, text);
                add_units(got);
                got = TOK(NULL, set);
            }
            finish();
        }
    }
}

/* 写し CHANGE が変える単位。 */
static void changes(const char *label, UNIT *(*change)(UNIT *text)) {
    DWORD unit;
    for (unit = 1; unit < 1u << 8 * sizeof(UNIT); unit++) {
        UNIT text[2];
        text[0] = (UNIT)unit;
        text[1] = 0;
        if (change(text) != text) {
            add_text("moved ");
        }
        if (text[0] != (UNIT)unit) {
            add_text(label);
            add_number(unit);
            add('=');
            add_number(text[0] & ((1u << 8 * sizeof(UNIT)) - 1));
            finish();
        }
    }
}

static void copied(void) {
    static const UNIT text[4] = {'d', 'u', 'p', 0};
    UNIT *copy = DUP(text);
    add_text("dup=");
    add_units(copy);
    add(copy == text ? '!' : '.');
    add(copy != NULL && ((DWORD)copy & 7u) == 0 ? '8' : '?');
    free(copy);
    finish();
}

static void text_grid(void) {
    searches();
    compares();
    copies();
    tokens();
    changes("low.", LWR);
    changes("up.", UPR);
    copied();
}
