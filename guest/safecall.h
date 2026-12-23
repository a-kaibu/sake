/*
 * 長さを確かめる C ランタイムの関数を呼び、入れ物と印を行に書く部品 (UNIT と ROOM を決めて、crtcase.h の後に取り込む)。
 *
 * 入れ物は 0 を `.` と書く。errno が変われば `e番号`、最後のエラーが変われば `!番号`、引数の誤りの知らせ (OutputDebugStringA) が出れば `?`。
 */
IMPORT DWORD WINAPI RemoveVectoredExceptionHandler(void *handler);

static UNIT buffer[ROOM + 1];
static DWORD notices;

static long WINAPI noticed(ExceptionPointers *pointers) {
    if (pointers->record->code == 0x40010006u) {
        notices++;
        return -1;
    }
    return 0;
}

static void begin(void) {
    *_errno() = 99;
    SetLastError(MARK);
    notices = 0;
}

static void add_marks(void) {
    DWORD error = GetLastError();
    if (*_errno() != 99) {
        add('e');
        add_number((DWORD)*_errno());
    }
    add_error(error);
    if (notices != 0) {
        add('?');
    }
}

static inline void add_units(const UNIT *text, DWORD count) {
    DWORD at;
    for (at = 0; at < count; at++) {
        add(text[at] == 0 ? '.' : (char)text[at]);
    }
}

static inline void add_answer(int answer) {
    add(' ');
    add_number((DWORD)answer);
    add_marks();
    add(':');
    add_units(buffer, ROOM);
}

static inline void add_label(const char *name, DWORD a, DWORD b) {
    add_text(name);
    add('.');
    add_number(a);
    add('.');
    add_number(b);
    add('=');
}

static inline int answered(int answer) {
    add(' ');
    add('[');
    add_units(buffer, ROOM);
    add(']');
    return answer;
}
