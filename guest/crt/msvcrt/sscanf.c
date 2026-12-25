/* ---- 文字列から書式で読む (sscanf) --------------------------------------------------------- */

/* 変換の大きさの指定。 */
typedef enum {
    SCAN_DEFAULT,
    SCAN_SHORT,
    SCAN_LONG,
    SCAN_LONG_LONG,
} ScanSize;

/* 一つの変換の指定。width は 0 なら指定無し。 */
typedef struct {
    int suppress;
    size_t width;
    ScanSize size;
    char kind;
} ScanSpec;

/* 変換の指定 (% の後) を読み、変換の字の次を指す位置を返す。 */
static const char *scan_spec(const char *f, ScanSpec *spec) {
    memset(spec, 0, sizeof(*spec));
    if (*f == '*') {
        spec->suppress = 1;
        f++;
    }
    while (*f >= '0' && *f <= '9') {
        spec->width = spec->width * 10 + (size_t)(*f++ - '0');
    }
    for (;;) {
        if (*f == 'h') {
            spec->size = SCAN_SHORT;
            f++;
        } else if (*f == 'l' && f[1] == 'l') {
            spec->size = SCAN_LONG_LONG;
            f += 2;
        } else if (*f == 'l' || *f == 'L' || *f == 'w') {
            spec->size = SCAN_LONG;
            f++;
        } else if (*f == 'I' && f[1] == '6' && f[2] == '4') {
            spec->size = SCAN_LONG_LONG;
            f += 3;
        } else if (*f == 'I' && f[1] == '3' && f[2] == '2') {
            spec->size = SCAN_DEFAULT;
            f += 3;
        } else if (*f == 'I') {
            spec->size = sizeof(size_t) == 8 ? SCAN_LONG_LONG : SCAN_DEFAULT;
            f++;
        } else {
            break;
        }
    }
    spec->kind = *f;
    return *f == 0 ? f : f + 1;
}

/* 読む位置と、この変換が読んでよい残りの字数。past_end は文字列の終わりを読んで数えた字数 (%n に足る)、prefix_end は
 * 接頭辞 0x の後に何も無く終わったか。 */
typedef struct {
    const unsigned char *at;
    size_t room;
    size_t past_end;
    int prefix_end;
} ScanField;

/* 次の字 (幅を使い切ったか文字列の終わりなら 0)。 */
static int scan_peek(const ScanField *field) {
    return field->room == 0 ? 0 : *field->at;
}

static int scan_take(ScanField *field) {
    field->room--;
    return *field->at++;
}

static int digit_value(int c) {
    if (c >= '0' && c <= '9') {
        return c - '0';
    }
    if (c >= 'a' && c <= 'z') {
        return c - 'a' + 10;
    }
    if (c >= 'A' && c <= 'Z') {
        return c - 'A' + 10;
    }
    return 99;
}

/* 整数を読む。base が 0 なら接頭辞で決める (%i)。prefix なら 0x を読み飛ばす (%x と %X。%p は読まない)。
 * 数字が無ければ 0 を返す。あふれは 2^64 を法とする。
 *
 * Windows の msvcrt は、0 の次の字を幅を越えても読んで x かを調べる。x なら幅に数えて次へ進み、幅を使い切れば数字が
 * 無いので失敗。%i で x でなく幅を使い切る時は、読んだ字 (終わりの 0 も) を戻さない。 */
static int scan_integer(ScanField *field, unsigned int base, int prefix, unsigned long long *value) {
    int negative = 0;
    int digits = 0;
    unsigned long long total = 0;
    int c = scan_peek(field);
    if (c == '+' || c == '-') {
        negative = c == '-';
        scan_take(field);
    }
    if (prefix && scan_peek(field) == '0') {
        scan_take(field);
        c = *field->at;
        if (c == 'x' || c == 'X') {
            field->at++;
            if (field->room != 0) {
                field->room--;
            }
            if (field->room == 0) {
                field->prefix_end = *field->at == 0;
                return 0;
            }
            field->prefix_end = *field->at == 0;
            base = 16;
        } else {
            digits = 1;
            if (base == 0) {
                base = 8;
                if (field->room == 0) {
                    if (c == 0) {
                        field->past_end++;
                    } else {
                        field->at++;
                    }
                }
            }
        }
    }
    if (base == 0) {
        base = 10;
    }
    while (scan_peek(field) != 0 && (unsigned int)digit_value(scan_peek(field)) < base) {
        total = total * base + (unsigned int)digit_value(scan_take(field));
        digits = 1;
    }
    *value = negative ? 0 - total : total;
    return digits;
}

static void store_integer(void *to, ScanSize size, unsigned long long value) {
    if (size == SCAN_SHORT) {
        *(short *)to = (short)value;
    } else if (size == SCAN_LONG_LONG) {
        *(unsigned long long *)to = value;
    } else {
        *(int *)to = (int)value;
    }
}

/* 浮動小数点数の字を進める。指数の字と符号は、数字が続かなくても読み進める。数字が無ければ 0 を返す。 */
static int scan_float(ScanField *field) {
    int digits = 0;
    int c = scan_peek(field);
    if (c == '+' || c == '-') {
        scan_take(field);
    }
    while (scan_peek(field) >= '0' && scan_peek(field) <= '9') {
        scan_take(field);
        digits = 1;
    }
    if (scan_peek(field) == '.') {
        scan_take(field);
        while (scan_peek(field) >= '0' && scan_peek(field) <= '9') {
            scan_take(field);
            digits = 1;
        }
    }
    c = scan_peek(field);
    if (digits && (c == 'e' || c == 'E')) {
        scan_take(field);
        c = scan_peek(field);
        if (c == '+' || c == '-') {
            scan_take(field);
        }
        while (scan_peek(field) >= '0' && scan_peek(field) <= '9') {
            scan_take(field);
        }
    }
    return digits;
}

/* %f などの結果を置く。start から始まる数の列は scan_float が確かめたもの。 */
static void store_float(void *to, ScanSize size, const char *start) {
    ScannedNumber read = read_decimal(start);
    int single = size != SCAN_LONG && size != SCAN_LONG_LONG;
    int precision = single ? 24 : 53;
    int exponent_bits = single ? 8 : 11;
    unsigned long long bits = read.count == 0 ? 0 : scale_decimal(read.digits, read.count, read.power, precision, exponent_bits);
    if (read.negative) {
        bits |= 1ull << (precision + exponent_bits - 1);
    }
    if (single) {
        unsigned int low = (unsigned int)bits;
        memcpy(to, &low, sizeof(low));
    } else {
        memcpy(to, &bits, sizeof(bits));
    }
}

/* %[ の字の組を読み、] の次を指す位置を返す (] が無ければ NULL)。 */
static const char *scan_set(const char *f, unsigned char set[256]) {
    int negate = 0;
    int i;
    int last = -1;
    memset(set, 0, 256);
    if (*f == '^') {
        negate = 1;
        f++;
    }
    if (*f == ']') {
        set[']'] = 1;
        last = ']';
        f++;
    }
    while (*f != 0 && *f != ']') {
        unsigned char c = (unsigned char)*f++;
        if (c == '-' && last >= 0 && *f != 0 && *f != ']') {
            int to = (unsigned char)*f++;
            int from = last;
            if (from > to) {
                int swap = from;
                from = to;
                to = swap;
            }
            for (i = from; i <= to; i++) {
                set[i] = 1;
            }
            last = -1;
        } else {
            set[c] = 1;
            last = c;
        }
    }
    if (*f != ']') {
        return NULL;
    }
    if (negate) {
        for (i = 0; i < 256; i++) {
            set[i] = !set[i];
        }
    }
    return f + 1;
}

/* %s・%c・%[ の字を一つ置いて、次の置き場所を返す。wide なら 16 ビットの単位に広げる ("C" のロケール)。 */
static void *store_char(void *to, int wide, unsigned char c) {
    if (wide) {
        *(WCHAR *)to = c;
        return (WCHAR *)to + 1;
    }
    *(unsigned char *)to = c;
    return (unsigned char *)to + 1;
}

int sscanf(const char *text, const char *format, ...) {
    const unsigned char *input = (const unsigned char *)text;
    const unsigned char *at = input;
    const char *f = format;
    int assigned = 0;
    int converted = 0;
    int ran_out = 0;
    size_t past_end = 0;
    va_list args;
    if (text == NULL || format == NULL) {
        invalid_parameter();
        return EOF;
    }
    va_start(args, format);
    while (*f != 0) {
        ScanSpec spec;
        ScanField field;
        if (isspace((unsigned char)*f)) {
            while (isspace((unsigned char)*f)) {
                f++;
            }
            while (isspace(*at)) {
                at++;
            }
            continue;
        }
        if (*f != '%' || f[1] == '%') {
            unsigned char expected = (unsigned char)*f;
            if (*at != expected) {
                ran_out = *at == 0;
                break;
            }
            at++;
            f += expected == '%' ? 2 : 1;
            continue;
        }
        f = scan_spec(f + 1, &spec);
        if (spec.kind == 'n') {
            if (!spec.suppress) {
                store_integer(va_arg(args, void *), spec.size, (unsigned long long)((size_t)(at - input) + past_end));
            }
            continue;
        }
        if (spec.kind != 'c' && spec.kind != 'C' && spec.kind != '[') {
            while (isspace(*at)) {
                at++;
            }
        }
        if (*at == 0) {
            ran_out = 1;
            break;
        }
        field.at = at;
        field.room = spec.width != 0 ? spec.width : (size_t)-1;
        field.past_end = 0;
        field.prefix_end = 0;
        if (spec.kind == 'd' || spec.kind == 'i' || spec.kind == 'u' || spec.kind == 'o' || spec.kind == 'x' ||
            spec.kind == 'X' || spec.kind == 'p') {
            unsigned int base = spec.kind == 'i' ? 0 : spec.kind == 'o' ? 8 : spec.kind == 'd' || spec.kind == 'u' ? 10 : 16;
            unsigned long long value;
            if (spec.kind == 'p') {
                spec.size = sizeof(void *) == 8 ? SCAN_LONG_LONG : SCAN_DEFAULT;
            }
            int prefix = spec.kind == 'i' || spec.kind == 'x' || spec.kind == 'X';
            if (!scan_integer(&field, base, prefix, &value)) {
                /* 数字の前に文字列が終われば、変換の失敗ではなく入力の終わり。 */
                ran_out = field.prefix_end || (field.room != 0 && *field.at == 0);
                break;
            }
            if (!spec.suppress) {
                store_integer(va_arg(args, void *), spec.size, value);
                assigned++;
            }
        } else if (spec.kind == 'e' || spec.kind == 'E' || spec.kind == 'f' || spec.kind == 'g' || spec.kind == 'G') {
            /* 幅で切った列だけを値にするので、読んだ字を写して終わりを置く。指数の桁がいくら長くても数は同じなので、
             * 写しには先頭の空白が無く、長さは読んだ字数。 */
            size_t length;
            char *copy;
            if (!scan_float(&field)) {
                ran_out = field.room != 0 && *field.at == 0;
                break;
            }
            length = (size_t)(field.at - at);
            if (!spec.suppress) {
                copy = (char *)malloc(length + 1);
                if (copy == NULL) {
                    break;
                }
                memcpy(copy, at, length);
                copy[length] = 0;
                store_float(va_arg(args, void *), spec.size, copy);
                free(copy);
                assigned++;
            }
        } else if (spec.kind == 's' || spec.kind == 'S' || spec.kind == 'c' || spec.kind == 'C' || spec.kind == '[') {
            unsigned char set[256];
            int character = spec.kind == 'c' || spec.kind == 'C';
            /* %S と %C は、大きさの指定が無ければ広い字。 */
            int wide = spec.size == SCAN_LONG || (spec.size != SCAN_SHORT && (spec.kind == 'S' || spec.kind == 'C'));
            void *to = spec.suppress ? NULL : va_arg(args, void *);
            if (spec.kind == '[') {
                f = scan_set(f, set);
                if (f == NULL) {
                    break;
                }
            }
            if (character && spec.width == 0) {
                field.room = 1;
            }
            while (scan_peek(&field) != 0) {
                int c = scan_peek(&field);
                if (spec.kind == '[' ? !set[c] : !character && isspace(c)) {
                    break;
                }
                scan_take(&field);
                if (to != NULL) {
                    to = store_char(to, wide, (unsigned char)c);
                }
            }
            if (field.at == at) {
                break;
            }
            if (to != NULL) {
                if (!character) {
                    store_char(to, wide, 0);
                }
                assigned++;
            }
        } else {
            break;
        }
        converted = 1;
        at = field.at;
        past_end += field.past_end;
    }
    va_end(args);
    return ran_out && assigned == 0 && !converted ? EOF : assigned;
}
