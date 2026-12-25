/*
 * 記述の、作る面に関わらない旗 (DDSD_FVF など) と、その欄の値のどれが、面の記述に残るか。
 */
#include "ddmake.h"

static void row(DWORD root, DWORD flags, DWORD field, DWORD value, DWORD place) {
    void *made = NULL;
    HRESULT hr;
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = HAS_CAPS | HAS_SIZE | flags;
    desc[2] = 8;
    desc[3] = 16;
    desc[26] = PLAIN | place;
    if ((flags & HAS_FORMAT) != 0) {
        desc[18] = 32;
        desc[19] = 0x40;
        desc[21] = 32;
        desc[22] = 0xff0000;
        desc[23] = 0xff00;
        desc[24] = 0xff;
    }
    if (field != 0) {
        desc[field] = value;
    }
    put(ROOTS[root].name);
    word("flags", flags);
    word("field", field);
    word("value", value);
    word("place", place);
    hr = ((CALL4)SLOT(dd[root], 6))(dd[root], desc, &made, NULL);
    word("hr", (DWORD)hr);
    if (hr == 0) {
        described(made, root);
        release(made);
    }
    put("\r\n");
}

void entry(void) {
    static const DWORD FIELDS[] = {0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 25, 30};
    static const DWORD VALUES[] = {1, 0x20, 0x152, 0xffffffffu};
    DWORD root;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfvf: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < sizeof FIELDS / sizeof FIELDS[0]; i++) {
            if (root >= 2 && FIELDS[i] > 26) {
                continue;
            }
            row(root, 0x200000, FIELDS[i], 0x152, SYSTEM);
        }
        for (i = 0; i < 4; i++) {
            row(root, 0x200000, 18, VALUES[i], SYSTEM);
            row(root, 0x200000, 18, VALUES[i], VIDEO);
            row(root, 0x201000, 18, VALUES[i], SYSTEM);
        }
        row(root, 0x201000, 0, 0, SYSTEM);
        row(root, 0x201000, 0, 0, VIDEO);
        row(root, 0x200000, 0, 0, VIDEO);
        /* ほかの旗を一つずつ、欄が 0 と 1 で。 */
        for (k = 0; k < 32; k++) {
            static const BYTE FIELD_OF[32] = {0, 0, 0, 4, 0, 5, 6, 7, 0, 0, 0, 9, 0, 10, 12, 14, 16, 6, 6, 4, 30, 18, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0};
            if (k < 3 || k == 5 || k == 12) {
                continue;
            }
            row(root, 1u << k, 0, 0, SYSTEM);
            if (FIELD_OF[k] != 0 && FIELD_OF[k] != 9) {
                row(root, 1u << k, FIELD_OF[k], 1, SYSTEM);
            }
        }
    }
    end_all();
    put("ddfvf: exit\r\n");
    ExitProcess(42);
}
