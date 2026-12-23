/*
 * crypt32 の CryptBinaryToStringA の、足りない入れ物の切れ方。書式と旗と長さごとに、入れ物の全ての大きさで呼ぶ。
 *
 * - s<書式と旗>.<長さ>.<入れ物の大きさ>=<答え> <長さ> <書かれた字の数> <その最後の 8 字>。長さが入れ物の大きさのままなら 0 と書く。
 */
#include "cryptrow.h"

#define PERCENT 0x08000000u
#define HASHED 0x10000000u

static char text[1200];

typedef struct {
    BOOL answer;
    DWORD count;
    DWORD error;
} RESULT;

static RESULT call(DWORD size, DWORD flags, char *place, DWORD count) {
    RESULT got;
    got.count = count;
    SetLastError(MARK);
    got.answer = CryptBinaryToStringA(data, size, flags, place, &got.count);
    got.error = GetLastError();
    return got;
}

/*
 * 入れ物の全ての大きさで A の関数を呼び、書かれた字か答えの変わり目だけを書く。答えの変わり目は、長さが入れ物の大きさでなくなるか、
 * エラーが変わる所。
 */
static void steps(DWORD format, DWORD size) {
    DWORD length = call(size, format, NULL, 0).count;
    DWORD capacity, i, before = 0;
    RESULT last = {2, 0, 0};
    for (capacity = 0; capacity <= length + 1; capacity++) {
        RESULT got;
        DWORD written = 0;
        for (i = 0; i <= capacity; i++) {
            text[i] = '#';
        }
        got = call(size, format, text, capacity);
        for (i = 0; i <= capacity; i++) {
            if (text[i] != '#') {
                written = i + 1;
            }
        }
        if (got.count == capacity) {
            got.count = 0;
        }
        if (written == before && got.answer == last.answer && got.count == last.count && got.error == last.error) {
            continue;
        }
        add_text("s");
        add_number(format);
        add_text(".");
        add_number(size);
        add_text(".");
        add_number(capacity);
        add_text("=");
        add((char)('0' + got.answer));
        add_text(" ");
        add_number(got.count);
        add_error(got.error);
        add_text(" ");
        add_number(written);
        add_text(" ");
        for (i = written > 8 ? written - 8 : 0; i < written; i++) {
            add_unit((unsigned char)text[i]);
        }
        finish();
        before = written;
        last = got;
    }
}

void entry(void) {
    static const DWORD STEPS[] = {0, 1, 4, 5, 0xA, 0xB, 0xC, 0xD, NOCRLF, NOCRLF | 1, NOCRLF | 4, NOCRLF | 5, NOCRLF | 0xA, NOCRLF | 0xB,
                                  NOCR, NOCR | 1, NOCR | 5, NOCR | 0xB, PERCENT, PERCENT | 1, HASHED | 5};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptstep: start\r\n");
    fill_data();
    for (i = 0; i < sizeof(STEPS) / sizeof(STEPS[0]); i++) {
        steps(STEPS[i], 17);
    }
    steps(1, 49);
    steps(0, 49);
    put("cryptstep: end\r\n");
    ExitProcess(42);
}
