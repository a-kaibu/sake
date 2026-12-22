/*
 * msdmo の DMO_MEDIA_TYPE (Mo*MediaType)。
 *
 * 各行は、呼び出しの中で pUnk に届いた呼び出し (書き方は guest/unknown.h)、答え、変わった最後のエラー (`!<値>`)、構造体の中身。構造体は
 * 0xCC で埋めてから渡す。中身は、18 の語のうち 0 でも 0xCCCCCCCC でもない語を `<番目>:<値>`、0xCCCCCCCC の語を `<番目>:c` と書く。番地の語は
 * 値を書かず、pUnk は `u`、書式のブロックは `*<HeapSize の大きさ>` とその初めのバイト (4 つまで)、元と同じ番地なら `=`。create.* は
 * pUnk から後ろの語だけを書く (前の語は割り当てたままの中身)。
 */
#include "unknown.h"

typedef struct {
    DWORD words[18];
} TYPE;

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT DWORD WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);
IMPORT long WINAPI MoInitMediaType(TYPE *type, DWORD size);
IMPORT long WINAPI MoFreeMediaType(TYPE *type);
IMPORT long WINAPI MoCopyMediaType(TYPE *to, const TYPE *from);
IMPORT long WINAPI MoCreateMediaType(TYPE **type, DWORD size);
IMPORT long WINAPI MoDeleteMediaType(TYPE *type);
IMPORT long WINAPI MoDuplicateMediaType(TYPE **to, const TYPE *from);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT void WINAPI CoTaskMemFree(void *block);

/* pUnk・書式の大きさ・書式の番地の語の番目。 */
enum { OWNER = 15, SIZE = 16, FORMAT = 17 };

static Unknown object = {UNKNOWN, 'o', 1};
static char fixed[8] = "fixed";

/* `from` 番目からの語。 */
static void words_from(int from, const TYPE *type, DWORD known) {
    int at, unit;
    for (at = from; at < 18; at++) {
        DWORD word = type->words[at];
        if (word == 0) {
            continue;
        }
        add(' ');
        add_number((DWORD)at);
        add(':');
        if (word == 0xCCCCCCCCu) {
            add('c');
        } else if (at == OWNER && word == (DWORD)&object) {
            add('u');
        } else if (at == FORMAT && word == known) {
            add('=');
        } else if (at == FORMAT) {
            DWORD size = HeapSize(GetProcessHeap(), 0, (void *)word);
            add('*');
            add_number(size);
            if (known != 0) {
                add(',');
                for (unit = 0; unit < 4 && (DWORD)unit < size; unit++) {
                    add_hex(((unsigned char *)word)[unit], 2);
                }
            }
        } else {
            add_number(word);
        }
    }
}

static void words(const TYPE *type, DWORD known) {
    words_from(0, type, known);
}

static void fill(TYPE *type) {
    int at;
    for (at = 0; at < 18; at++) {
        type->words[at] = 0xCCCCCCCCu;
    }
}

/* 欄の全てに値のある、書式が `size` バイト (block なら呼んだ側のブロック、他は NULL) の型。 */
static void sample(TYPE *type, DWORD owner, DWORD size, void *block) {
    int at;
    for (at = 0; at < 15; at++) {
        type->words[at] = 0x100u + (DWORD)at;
    }
    type->words[OWNER] = owner;
    type->words[SIZE] = size;
    type->words[FORMAT] = (DWORD)block;
}

static void answer(long got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static void start(const char *label) {
    add_text(label);
    SetLastError(MARK);
}

static void *filled_block(DWORD size) {
    unsigned char *block = CoTaskMemAlloc(size);
    DWORD at;
    for (at = 0; at < size; at++) {
        block[at] = (unsigned char)(0xA0 + at);
    }
    return block;
}

static void init(const char *label, DWORD size) {
    TYPE type;
    fill(&type);
    start(label);
    answer(MoInitMediaType(&type, size));
    words(&type, 0);
    finish();
}

static void copy(const char *label, DWORD owner, DWORD size, void *block) {
    TYPE from, to;
    long got;
    fill(&to);
    sample(&from, owner, size, block);
    start(label);
    got = MoCopyMediaType(&to, &from);
    answer(got);
    words(&to, (DWORD)block);
    finish();
    if (got == 0) {
        add_text(label);
        add_text(".free");
        SetLastError(MARK);
        answer(MoFreeMediaType(&to));
        words(&to, 0);
        finish();
    }
}

void entry(void) {
    TYPE type;
    TYPE *made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mediatype: start\r\n");

    start("init.null");
    answer(MoInitMediaType(NULL, 0));
    finish();
    start("init.null.size");
    answer(MoInitMediaType(NULL, 5));
    finish();
    init("init.0", 0);
    init("init.1", 1);
    init("init.28", 0x28);
    init("init.huge", 0xFFFFFFF0u);
    init("init.most", 0xFFFFFFFFu);

    start("free.null");
    answer(MoFreeMediaType(NULL));
    finish();
    sample(&type, 0, 0, NULL);
    start("free.empty");
    answer(MoFreeMediaType(&type));
    words(&type, 0);
    finish();
    sample(&type, (DWORD)&object, 5, filled_block(5));
    start("free.whole");
    answer(MoFreeMediaType(&type));
    words(&type, 0);
    finish();
    sample(&type, 0, 5, NULL);
    start("free.size");
    answer(MoFreeMediaType(&type));
    words(&type, 0);
    finish();
    sample(&type, 0, 0, filled_block(5));
    start("free.block");
    made = (TYPE *)type.words[FORMAT];
    answer(MoFreeMediaType(&type));
    words(&type, (DWORD)made);
    finish();

    fill(&type);
    start("copy.null.from");
    answer(MoCopyMediaType(&type, NULL));
    words(&type, 0);
    finish();
    start("copy.null.to");
    answer(MoCopyMediaType(NULL, &type));
    finish();
    start("copy.null.both");
    answer(MoCopyMediaType(NULL, NULL));
    finish();
    copy("copy.empty", 0, 0, NULL);
    copy("copy.whole", (DWORD)&object, 5, filled_block(5));
    copy("copy.owner", (DWORD)&object, 0, NULL);
    copy("copy.size", (DWORD)&object, 5, NULL);
    copy("copy.block", (DWORD)&object, 0, fixed);
    copy("copy.huge", (DWORD)&object, 0xFFFFFFF0u, fixed);

    start("create.null");
    answer(MoCreateMediaType(NULL, 0));
    finish();
    made = (TYPE *)0x5A5A5A5Au;
    start("create.0");
    answer(MoCreateMediaType(&made, 0));
    add_text(" size ");
    add_number(HeapSize(GetProcessHeap(), 0, made));
    words_from(OWNER, made, 0);
    finish();
    start("delete.0");
    answer(MoDeleteMediaType(made));
    finish();
    made = (TYPE *)0x5A5A5A5Au;
    start("create.5");
    answer(MoCreateMediaType(&made, 5));
    words_from(OWNER, made, 0);
    finish();
    made->words[OWNER] = (DWORD)&object;
    start("delete.5");
    answer(MoDeleteMediaType(made));
    finish();
    made = (TYPE *)0x5A5A5A5Au;
    start("create.huge");
    answer(MoCreateMediaType(&made, 0xFFFFFFF0u));
    add_text(made == NULL ? " null" : made == (TYPE *)0x5A5A5A5Au ? " kept" : " made");
    finish();
    start("delete.null");
    answer(MoDeleteMediaType(NULL));
    finish();

    sample(&type, (DWORD)&object, 5, filled_block(5));
    start("duplicate.null.to");
    answer(MoDuplicateMediaType(NULL, &type));
    finish();
    made = (TYPE *)0x5A5A5A5Au;
    start("duplicate.null.from");
    answer(MoDuplicateMediaType(&made, NULL));
    add_text(made == NULL ? " null" : made == (TYPE *)0x5A5A5A5Au ? " kept" : " made");
    finish();
    start("duplicate.whole");
    answer(MoDuplicateMediaType(&made, &type));
    add_text(" size ");
    add_number(HeapSize(GetProcessHeap(), 0, made));
    words(made, type.words[FORMAT]);
    finish();
    start("duplicate.delete");
    answer(MoDeleteMediaType(made));
    finish();
    type.words[SIZE] = 0xFFFFFFF0u;
    made = (TYPE *)0x5A5A5A5Au;
    start("duplicate.huge");
    answer(MoDuplicateMediaType(&made, &type));
    add_text(made == NULL ? " null" : made == (TYPE *)0x5A5A5A5Au ? " kept" : " made");
    finish();
    put("mediatype: end\r\n");
    ExitProcess(42);
}
