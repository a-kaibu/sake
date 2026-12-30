/*
 * crypt32 の CryptBinaryToStringA・CryptBinaryToStringW に、大きさの違う入れ物を渡す。
 *
 * - r<書式><A か W>.<長さ>.<入れ物の大きさ>: `#` で埋めた入れ物の大きさを変えた答えと長さと、入れ物の中身。
 *
 * 文字列の書き方は cryptrow.h の add_unit。各呼び出しの前に最後のエラーを 1234 にし、変わっていれば `!<16 進>` を足す。
 */
#include "cryptenc.h"

static void room(DWORD format, DWORD size, DWORD capacity) {
    RESULT got;
    DWORD i;
    int which;
    for (which = 0; which < 2; which++) {
        DWORD last = 0;
        clear();
        got = which == 0 ? call_a(data, size, format, narrow, capacity) : call_w(data, size, format, wide, capacity);
        add_text("r");
        add_number(format);
        add_text(which == 0 ? "A." : "W.");
        add_number(size);
        add_text(".");
        add_number(capacity);
        add_text("=");
        add_result(got);
        add_text(" ");
        for (i = 0; i < ROOM; i++) {
            if ((which == 0 ? (WCHAR)(unsigned char)narrow[i] : wide[i]) != '#') {
                last = i + 1;
            }
        }
        for (i = 0; i < last; i++) {
            WCHAR unit = which == 0 ? (WCHAR)(unsigned char)narrow[i] : wide[i];
            if (unit == '#') {
                add_text("#");
            } else {
                add_unit((unsigned char)unit);
            }
        }
        finish();
    }
}

static void rooms(DWORD format, DWORD size) {
    DWORD length = call_a(data, size, format, NULL, 0).count;
    /* 見出しと字の列は、途中のどの大きさでも書く分が変わりうる。 */
    int all = size == 3 && (format == 0 || format == 5 || format == 9 || format == 0xB);
    DWORD capacity;
    for (capacity = 0; capacity <= length + 1; capacity++) {
        if (all || capacity < 14 || capacity + 5 > length) {
            room(format, size, capacity);
        }
    }
}

void entry(void) {
    DWORD format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptroom: start\r\n");
    fill_data();
    for (format = 0; format < 14; format++) {
        rooms(format, 3);
    }
    rooms(4, 9);
    rooms(5, 17);
    rooms(0xC, 9);
    put("cryptroom: end\r\n");
    ExitProcess(42);
}
