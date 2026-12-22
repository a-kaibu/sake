/*
 * 書式と答えの一行を書く部品 (UNIT を char、ROOM を入れ物の大きさにして、safecall.h の後に取り込む)。
 *
 * 行は `札.書式.番号=答え印:文`。長い文は `長さ/先頭の 20 字..末尾の 20 字`。
 */
/* 浮動小数点数のビット。 */
typedef union {
    unsigned long long bits;
    double value;
} Real;

/* 文を、長ければ先頭と末尾だけ書く。 */
static void add_text_cut(void) {
    DWORD length = strlen(buffer), at;
    if (length <= 60) {
        add_text(buffer);
        return;
    }
    add_number(length);
    add('/');
    add_units(buffer, 20);
    add_text("..");
    for (at = length - 20; at < length; at++) {
        add(buffer[at]);
    }
}

static void add_case(const char *label, const char *format, DWORD number) {
    add_text(label);
    add('.');
    add_text(format + 1);
    add('.');
    add_number(number);
    add('=');
}

static void add_written(int answer) {
    add_number((DWORD)answer);
    add_marks();
    add(':');
    add_text_cut();
    finish();
}
