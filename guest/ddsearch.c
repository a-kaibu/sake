/* EnumSurfaces の記述の欄ごとの照らし方。 */
#include "ddsearch.h"

/* 面を一つだけ作り、その記述を写して一つずつの欄を照らす。 */
static void fields(DWORD root) {
    static const struct wanted MADE = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}};
    static const DWORD KINDS[] = {0x11, 0x12, 0x14, 0x0a};
    DWORD bit;
    DWORD i;
    DWORD given;
    DWORD key[2] = {5, 5};
    mine_count = 1;
    make(root, &MADE, &mine[0]);
    ((CALL3)SLOT(mine[0], 29))(mine[0], (void *)8, key);
    for (given = 0; given < 2; given++) {
        for (bit = 0; bit < 32; bit++) {
            put(ROOTS[root].name);
            word("bit", 1u << bit);
            word("given", given);
            for (i = 0; i < 4; i++) {
                DWORD k;
                clear(root < 2 ? 0x7c : 0x6c);
                desc[1] = 1u << bit;
                if (given == 1) {
                    for (k = 2; k < 31; k++) {
                        desc[k] = 1;
                    }
                }
                put(" /");
                reset(1);
                search(root, KINDS[i]);
            }
            put("\r\n");
        }
    }
    /* 作った面の記述そのもの。それから一つの語ずつ変える。 */
    for (bit = 0; bit < 31; bit++) {
        put(ROOTS[root].name);
        word("changed", bit);
        for (i = 1; i < 4; i++) {
            clear(root < 2 ? 0x7c : 0x6c);
            ((CALL2)SLOT(mine[0], 22))(mine[0], desc);
            desc[9] = 0;
            if (bit != 0) {
                desc[bit] ^= bit == 1 ? 8 : 0x10;
            }
            put(" /");
            reset(1);
            search(root, KINDS[i]);
        }
        put("\r\n");
    }
    /* 大きさ、幅、高さ、形式だけの組を一つの語ずつ変える。 */
    for (bit = 0; bit < 31; bit++) {
        put(ROOTS[root].name);
        word("only.changed", bit);
        for (i = 1; i < 4; i++) {
            clear(root < 2 ? 0x7c : 0x6c);
            ((CALL2)SLOT(mine[0], 22))(mine[0], desc);
            desc[1] = 0x1007;
            desc[9] = 0;
            if (bit >= 2) {
                desc[bit] ^= 0x10;
            }
            put(" /");
            reset(1);
            search(root, KINDS[i]);
        }
        put("\r\n");
    }
    for (bit = 0; bit < 5; bit++) {
        static const DWORD SIZES[] = {0, 0x6c, 0x7c, 0x70, 0xffffffffu};
        put(ROOTS[root].name);
        word("desc.size", SIZES[bit]);
        for (i = 0; i < 4; i++) {
            clear(SIZES[bit]);
            put(" /");
            reset(0);
            search(root, KINDS[i]);
        }
        put("\r\n");
    }
    release(mine[0]);
}

/* 面にキーの無いとき・あるときに、四つのキーの旗と値を照らす。 */
static void keys(DWORD root) {
    static const struct wanted MADE = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    static const DWORD FLAGS[] = {0x2000, 0x4000, 0x8000, 0x10000};
    DWORD given;
    DWORD which;
    DWORD value;
    mine_count = 1;
    make(root, &MADE, &mine[0]);
    for (given = 0; given < 2; given++) {
        DWORD key[2] = {5, 5};
        if (given == 1) {
            ((CALL3)SLOT(mine[0], 29))(mine[0], (void *)8, key);
        }
        for (which = 0; which < 4; which++) {
            for (value = 0; value < 2; value++) {
                put(ROOTS[root].name);
                word("key", given);
                word("flag", FLAGS[which]);
                word("value", value * 5);
                clear(root < 2 ? 0x7c : 0x6c);
                desc[1] = FLAGS[which];
                desc[10 + 2 * which] = value * 5;
                desc[11 + 2 * which] = value * 5;
                reset(1);
                search(root, 0x12);
                put("\r\n");
            }
        }
    }
    release(mine[0]);
}

void entry(void) {
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddsearch: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        keys(root);
    }
    for (root = 0; root < ROOT_COUNT; root += 3) {
        fields(root);
    }
    end_all();
    put("ddsearch: exit\r\n");
    ExitProcess(42);
}
