/*
 * EnumSurfaces の記述の欄ごとの照らし方と、作れる面の列挙 (DDENUMSURFACES_CANBECREATED) の渡す記述。
 *
 * 作れる面を形式つきで列挙すると、表示装置の持つ低い段のモードの数だけ同じ形式の組が並ぶので、組の並びと数を確かめて書く。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *ENUM)(void *self, DWORD flags, void *desc, void *context, void *call);

static DWORD called;
static DWORD shown;
static DWORD sums[4];
static DWORD repeats;
static DWORD offered;
static void *mine[8];
static DWORD mine_count;
static DWORD sizes[128];
static DWORD size_runs[128];
static DWORD size_count;

static HRESULT WINAPI listed(void *surface, void *seen_desc, void *context) {
    const DWORD *words = seen_desc;
    DWORD i;
    DWORD sum = 0x811c9dc5u;
    (void)context;
    for (i = 0; i < words[0] / 4; i++) {
        if (i != 2 && i != 3 && i != 4 && i != 9) {
            sum = (sum ^ words[i]) * 0x01000193u;
        }
    }
    if (called < 3) {
        sums[called] = sum;
    }
    if (sum == sums[called % 3]) {
        repeats++;
    }
    if (size_count > 0 && sizes[size_count - 1] == (words[3] << 16 | words[2])) {
        size_runs[size_count - 1]++;
    } else if (size_count < 128) {
        sizes[size_count] = words[3] << 16 | words[2];
        size_runs[size_count] = 1;
        size_count++;
    }
    called++;
    offered += surface == NULL;
    if (called > shown) {
        if (surface != NULL) {
            release(surface);
        }
        return 1;
    }
    put(" [");
    if (surface == NULL) {
        put("null");
        for (i = 0; i < words[0] / 4; i++) {
            /* 主面の大きさは画面で決まるので書かない。 */
            if (words[i] != 0 && !((words[26] & 0x200) != 0 && (i == 2 || i == 3))) {
                char name[3] = {(char)('0' + i / 10), (char)('0' + i % 10), 0};
                word(name, words[i]);
            }
        }
    } else {
        for (i = 0; i < mine_count; i++) {
            if (mine[i] == surface) {
                put_hex(i);
            }
        }
        release(surface);
    }
    put("]");
    return 1;
}

static void reset(DWORD most) {
    called = 0;
    repeats = 0;
    offered = 0;
    size_count = 0;
    shown = most;
}

static void search(DWORD root, DWORD flags) {
    HRESULT hr = ((ENUM)SLOT(dd[root], 9))(dd[root], flags, desc, NULL, (void *)listed);
    word("hr", (DWORD)hr);
    if (offered == 0) {
        word("calls", called);
    } else {
        /* 大きさごとの数は、つないだ画面の持つモードの数で変わるので、どの大きさも同じ数かだけを書く。 */
        DWORD i;
        DWORD even = 1;
        for (i = 0; i < size_count; i++) {
            even &= size_runs[i] == size_runs[0];
        }
        word("sizes", size_count);
        word("many", size_runs[0] > 1);
        word("even", even);
        word("repeats", repeats == called);
    }
}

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

/* 作れる面の列挙。 */
static void creatable(DWORD root) {
    static const struct wanted ASKED[] = {
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x60, 0, 8, 0, 0, 0, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x4, 0x31545844, 0, 0, 0, 0, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {TEXTURE | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {ZBUFFER | VIDEO, 0, 0, 0}, {0x400, 0, 16, 0, 0xffff, 0, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {PLAIN | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS, 0, 0, 0, {TEXTURE, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {TEXTURE | MIPMAP | COMPLEX | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {ZBUFFER | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {PLAIN | TEXTURE, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {0x100, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 0, 8, 0, {PLAIN, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 5000, 5000, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
    };
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof ASKED / sizeof ASKED[0]; i++) {
        clear(root < 2 ? 0x7c : 0x6c);
        desc[1] = ASKED[i].flags;
        desc[2] = ASKED[i].height;
        desc[3] = ASKED[i].width;
        if ((ASKED[i].flags & HAS_FORMAT) != 0) {
            desc[18] = 32;
            for (k = 0; k < 7; k++) {
                desc[19 + k] = ASKED[i].format[k];
            }
        }
        desc[26] = ASKED[i].caps[0];
        put(ROOTS[root].name);
        word("creatable", i);
        reset(4);
        search(root, 0x0a);
        put("\r\n");
        if (i < 2) {
            for (k = 0; k < size_count; k++) {
                put(" ");
                put_hex(sizes[k]);
            }
            put("\r\n");
        }
    }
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
        creatable(root);
    }
    for (root = 0; root < ROOT_COUNT; root += 3) {
        fields(root);
    }
    end_all();
    put("ddsearch: exit\r\n");
    ExitProcess(42);
}
