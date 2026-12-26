/*
 * 書式を読んで書き出す関数のひな型。output.c が bytes.h と units.h の名前で一度ずつ取り込む。
 *
 * - UNIT: 書式の字と書き出す字の型。
 * - SEND(sink, c): 字を流れへ書く式。書けなければ 0。
 * - NARROWED(unit)・WIDENED(byte): 広い字と狭い字の一つを UNIT にする。書けない字は負の数。
 * - FULL_ERROR: 入れ物に入らない字を書こうとしたときに置く errno (0 なら置かない)。
 */

/* 書き出し先と、書いた字の数 (書けなければ -1)。流れでも入れ物でもなければ数えるだけ。 */
typedef struct {
    FILE *stream;
    UNIT *memory;
    /* 入れ物の残り。 */
    unsigned int room;
    int count;
    int overflowed;
} SINK;

static void PUT_ONE(SINK *sink, UNIT c) {
    if (sink->memory != NULL) {
        if (sink->room == 0) {
            if (FULL_ERROR != 0) {
                set_errno(FULL_ERROR);
            }
            sink->overflowed = 1;
            sink->count = -1;
            return;
        }
        sink->room--;
        *sink->memory++ = c;
    } else if (sink->stream != NULL && !SEND(sink, c)) {
        sink->count = -1;
        return;
    }
    sink->count++;
}

static void PUT_MANY(SINK *sink, UNIT c, int n) {
    while (n-- > 0 && sink->count >= 0) {
        PUT_ONE(sink, c);
    }
}

static void PUT_BYTES(SINK *sink, const char *text, int n) {
    while (n-- > 0 && sink->count >= 0) {
        PUT_ONE(sink, WIDENED(*text++));
    }
}

/* 書けない字があれば errno を EILSEQ にして、そこで書き出しを失敗にする。 */
static void PUT_UNITS(SINK *sink, const WCHAR *text, int n) {
    while (n-- > 0 && sink->count >= 0) {
        WCHAR unit = *text++;
        int c = NARROWED(unit);
        if (c < 0) {
            set_errno(EILSEQ);
            sink->count = -1;
            return;
        }
        PUT_ONE(sink, (UNIT)c);
    }
}

static void PUT_PIECE(SINK *sink, const Piece *piece) {
    int padding = piece->width - piece->length - piece->zeros - piece->prefix_length;
    int left = (piece->flags & FL_LEFT) != 0;
    int zeroed = (piece->flags & FL_LEADZERO) != 0;
    if (!left && !zeroed) {
        PUT_MANY(sink, ' ', padding);
    }
    PUT_BYTES(sink, piece->prefix, piece->prefix_length);
    PUT_MANY(sink, '0', !left && zeroed && padding > 0 ? piece->zeros + padding : piece->zeros);
    if (piece->units != NULL) {
        PUT_UNITS(sink, piece->units, piece->length);
    } else if (sizeof(UNIT) == sizeof(WCHAR) && piece->length > 1 && strnlen(piece->bytes, (size_t)piece->length) != (size_t)piece->length) {
        /* 広い字へ変える文字列の途中の 0 (計数つきの文字列だけにある) は、そこで書き出しの失敗になる。 */
        PUT_BYTES(sink, piece->bytes, (int)strnlen(piece->bytes, (size_t)piece->length));
        sink->count = -1;
    } else {
        PUT_BYTES(sink, piece->bytes, piece->length);
    }
    if (left) {
        PUT_MANY(sink, ' ', padding);
    }
}

/* 十進の数を、value の後ろに桁を足して読む。Windows の msvcrt は、引数から取った * の後の数字も同じように足す。 */
static const UNIT *READ_DIGITS(const UNIT *format, int *value) {
    unsigned int number = (unsigned int)*value;
    for (; *format >= '0' && *format <= '9'; format++) {
        number = number * 10 + (*format - '0');
    }
    *value = (int)number;
    return format;
}

/* % の次から、変換の字の前まで。大きさの字は h・l・w・j・I64・I32 と、読み飛ばす L・F・N と、次が整数の変換のときの
 * I・z・t。ll と j は I64 と同じ。 */
static const UNIT *READ_SPEC(const UNIT *format, Spec *spec, va_list *args) {
    int flags = 0;
    for (;; format++) {
        if (*format == '-') {
            flags |= FL_LEFT;
        } else if (*format == '+') {
            flags |= FL_SIGN;
        } else if (*format == ' ') {
            flags |= FL_SIGNSP;
        } else if (*format == '#') {
            flags |= FL_ALTERNATE;
        } else if (*format == '0') {
            flags |= FL_LEADZERO;
        } else {
            break;
        }
    }
    spec->width = 0;
    if (*format == '*') {
        format++;
        spec->width = va_arg(*args, int);
        if (spec->width < 0) {
            flags |= FL_LEFT;
            spec->width = -spec->width;
        }
    }
    format = READ_DIGITS(format, &spec->width);
    spec->precision = -1;
    if (*format == '.') {
        format++;
        spec->precision = 0;
        if (*format == '*') {
            format++;
            spec->precision = va_arg(*args, int);
            if (spec->precision < 0) {
                spec->precision = -1;
            }
        }
        format = READ_DIGITS(format, &spec->precision);
    }
    for (;; format++) {
        if (*format == 'l' && format[1] == 'l') {
            flags |= FL_I64;
            format++;
        } else if (*format == 'l') {
            flags |= FL_LONG;
        } else if (*format == 'h') {
            flags |= FL_SHORT;
        } else if (*format == 'w') {
            flags |= FL_WIDE;
        } else if (*format == 'j') {
            flags |= FL_I64;
        } else if (*format == 'I' && format[1] == '6' && format[2] == '4') {
            flags |= FL_I64;
            format += 2;
        } else if (*format == 'I' && format[1] == '3' && format[2] == '2') {
            flags &= ~FL_I64;
            format += 2;
        } else if (*format == 'I' || *format == 'z' || *format == 't') {
            UNIT next = format[1];
            if (next != 'd' && next != 'i' && next != 'o' && next != 'u' && next != 'x' && next != 'X') {
                break;
            }
            /* ポインタの大きさの整数。 */
            if (sizeof(void *) == 8) {
                flags |= FL_I64;
            }
        } else if (*format != 'L' && *format != 'F' && *format != 'N') {
            break;
        }
    }
    spec->flags = flags;
    return format;
}

/* 書式を確かめる関数が受け付ける変換か。a と A は受け付けず、大きさの字のうち I・z・t と、% の直後の % (whole) は字のまま書く。 */
static int STRICT_LETTER(int c, Conversion conversion, int whole) {
    return conversion == UNKNOWN_LETTER ? c == 'I' || c == 'z' || c == 't' || whole : c != 'a' && c != 'A';
}

/* format を sink へ書き出し、書いた字の数か -1 を返す。strict なら、% の指定の途中で終わる書式と知らない変換の字を引数の誤りとする。
 * 知らない変換の字は、幅と印を使わずにその字だけを書く。 */
static int OUTPUT(SINK *sink, const UNIT *format, va_list args, int strict) {
    Piece piece;
    va_list rest;
    UNIT c;
    __builtin_va_copy(rest, args);
    while ((c = *format++) != 0 && sink->count >= 0) {
        const UNIT *first = format;
        Conversion conversion;
        Spec spec;
        if (c != '%') {
            PUT_ONE(sink, c);
            continue;
        }
        format = READ_SPEC(format, &spec, &rest);
        c = *format;
        conversion = c == 0 ? UNKNOWN_LETTER : convert(&piece, &spec, c, sizeof(UNIT) == sizeof(WCHAR), &rest);
        if (conversion == REFUSED_LETTER || (strict && !STRICT_LETTER(c, conversion, c == '%' && format == first))) {
            invalid_parameter();
            return sink->count = -1;
        }
        if (c == 0) {
            break;
        }
        format++;
        if (conversion == UNKNOWN_LETTER) {
            PUT_ONE(sink, c);
        } else if ((c == 'c' || c == 'C') && piece.units != NULL && NARROWED(piece.unit) < 0) {
            /* 書けない一つの字は、幅も書かずに飛ばす。 */
            set_errno(EILSEQ);
        } else {
            PUT_PIECE(sink, &piece);
        }
    }
    va_end(rest);
    return sink->count;
}

/* 入れ物に入った文の後に 0 を置く。残りが無ければ errno を ERANGE にして 0 を返す。 */
static int PUT_END(SINK *sink) {
    if (sink->room == 0) {
        set_errno(ERANGE);
        return 0;
    }
    *sink->memory = 0;
    return 1;
}

/* INT_MAX を越える大きさは INT_MAX と同じ。入れ物が NULL なら数えるだけ。 */
static SINK MEMORY(UNIT *text, size_t room) {
    SINK sink = {NULL, text, (unsigned int)(room > INT_MAX ? INT_MAX : room), 0, 0};
    return sink;
}

/* count 字まで書く。入れ物が尽きれば終わりの 0 は書かない。 */
int VSNPRINTF(UNIT *text, size_t count, const UNIT *format, va_list args) {
    SINK sink = MEMORY(text, count);
    if (format == NULL || (text == NULL && count != 0)) {
        invalid_parameter();
        return -1;
    }
    OUTPUT(&sink, format, args, 0);
    if (text != NULL) {
        PUT_END(&sink);
    }
    return sink.count;
}

int VSPRINTF(UNIT *text, const UNIT *format, va_list args) {
    return VSNPRINTF(text, INT_MAX, format, args);
}

int VSCPRINTF(const UNIT *format, va_list args) {
    return VSNPRINTF(NULL, 0, format, args);
}

/* 入れ物に入りきらなかった答え。 */
#define TOO_SMALL (-2)

/* 終わりの 0 を含めて size 字の入れ物へ、書式を確かめて書く。大きさが (size_t)-1 でなければ、成功しても失敗しても最後の字に 0 を置く。 */
static int BOUNDED(UNIT *text, size_t size, const UNIT *format, va_list args) {
    SINK sink = MEMORY(text, size);
    int ended;
    if (size != UNLIMITED && size > INT_MAX) {
        invalid_parameter();
        return -1;
    }
    OUTPUT(&sink, format, args, 1);
    ended = sink.count >= 0 && PUT_END(&sink);
    if (size != UNLIMITED) {
        text[size - 1] = 0;
    }
    return ended ? sink.count : sink.count >= 0 || sink.overflowed ? TOO_SMALL : -1;
}

/* BOUNDED の失敗を、空の文字列と -1 にする。入りきらなければ ERANGE の引数の誤り。 */
static int CHECKED(UNIT *text, int result) {
    if (result >= 0) {
        return result;
    }
    text[0] = 0;
    if (result == TOO_SMALL) {
        refuse(ERANGE);
    }
    return -1;
}

int VSPRINTF_S(UNIT *text, size_t size, const UNIT *format, va_list args) {
    if (format == NULL || text == NULL || size == 0) {
        invalid_parameter();
        return -1;
    }
    return CHECKED(text, BOUNDED(text, size, format, args));
}

/* count 字で切った文を残すのは、count が入れ物より小さいときと、count が _TRUNCATE のとき。 */
int VSNPRINTF_S(UNIT *text, size_t size, size_t count, const UNIT *format, va_list args) {
    int result;
    if (format != NULL && text == NULL && size == 0 && count == 0) {
        return 0;
    }
    if (format == NULL || text == NULL || size == 0) {
        invalid_parameter();
        return -1;
    }
    result = BOUNDED(text, size > count ? count + 1 : size, format, args);
    if (result == TOO_SMALL && (size > count || count == UNLIMITED)) {
        return -1;
    }
    return CHECKED(text, result);
}

/* 可変引数を束ねて call を呼ぶ。 */
#define LISTED(call) \
    va_list args; \
    int result; \
    va_start(args, format); \
    result = call; \
    va_end(args); \
    return result;

int SPRINTF(UNIT *text, const UNIT *format, ...) {
    LISTED(VSPRINTF(text, format, args))
}

int SNPRINTF(UNIT *text, size_t count, const UNIT *format, ...) {
    LISTED(VSNPRINTF(text, count, format, args))
}

int SCPRINTF(const UNIT *format, ...) {
    LISTED(VSCPRINTF(format, args))
}

int SPRINTF_S(UNIT *text, size_t size, const UNIT *format, ...) {
    LISTED(VSPRINTF_S(text, size, format, args))
}

int SNPRINTF_S(UNIT *text, size_t size, size_t count, const UNIT *format, ...) {
    LISTED(VSNPRINTF_S(text, size, count, format, args))
}

#undef LISTED
#undef TOO_SMALL
