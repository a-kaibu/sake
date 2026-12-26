/*
 * Direct2D の描画の状態 (ID2D1DrawingStateBlock) が持つ文字の描き方のゲスト: 作る・持ち替える・取り出す・描画先から写す・描画先へ戻す・放すときの参照の数。
 */
#include "d2dpaint.h"

typedef struct {
    DWORD a;
    unsigned short b;
    unsigned short c;
    unsigned char d[8];
} Iid;

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const Iid *iid, void **factory);

static const Iid IID_DWRITE_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};

static void *writer;
static void *first;
static void *second;

static void *custom(float gamma) {
    void *params = NULL;
    SLOT(CALL6, writer, 12)(writer, bits(gamma), bits(0.5f), bits(1.0f), 1, 0, (DWORD)&params);
    return params;
}

/* 二つの描画の設定の参照の数 (AddRef した後の Release の戻り値)。 */
static void counted(const char *name) {
    DWORD got[2];
    got[0] = references(first);
    got[1] = references(second);
    words(name, got, 2);
}

/* 取り出した設定がどれか: 0 は NULL、1 と 2 はそれぞれの設定、3 は他。 */
static DWORD which(const void *got) {
    return got == NULL ? 0u : got == first ? 1u : got == second ? 2u : 3u;
}

static void given(const char *name, void *object, DWORD slot) {
    void *got = UNTOUCHED;
    SLOT(CALL1, object, slot)(object, (DWORD)&got);
    line(name, which(got));
    if (which(got) == 1 || which(got) == 2) {
        counted(name);
        release(got);
    }
}

static void set_target(void *params) {
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
}

static void set_block(void *block, void *params) {
    SLOT(CALL1, block, BLOCK_SET_TEXT_RENDERING_PARAMS)(block, (DWORD)params);
}

static void *made(const char *name, void *params) {
    void *block = UNTOUCHED;
    made_line(name, SLOT(CALL3, factory, FACTORY_CREATE_DRAWING_STATE_BLOCK)(factory, 0, (DWORD)params, (DWORD)&block), &block);
    return block;
}

static void keep(void *block) {
    SLOT(CALL1, target, TARGET_SAVE_DRAWING_STATE)(target, (DWORD)block);
}

static void restore(void *block) {
    SLOT(CALL1, target, TARGET_RESTORE_DRAWING_STATE)(target, (DWORD)block);
}

/* 描画の状態だけ: 作るときと持ち替えるときの参照。 */
static void alone(void) {
    void *empty = made("alone.empty", NULL), *block;
    given("alone.empty.get", empty, BLOCK_GET_TEXT_RENDERING_PARAMS);
    release(empty);
    block = made("alone.made", first);
    counted("alone.made");
    given("alone.get", block, BLOCK_GET_TEXT_RENDERING_PARAMS);
    set_block(block, first);
    counted("alone.again");
    set_block(block, second);
    counted("alone.replaced");
    given("alone.replaced.get", block, BLOCK_GET_TEXT_RENDERING_PARAMS);
    set_block(block, NULL);
    counted("alone.cleared");
    given("alone.cleared.get", block, BLOCK_GET_TEXT_RENDERING_PARAMS);
    set_block(block, first);
    line("alone.release", SLOT(CALL0, block, D3D9_RELEASE)(block));
    counted("alone.released");
}

/* 描画先から写す。 */
static void saved(void) {
    void *block = made("saved.made", NULL);
    set_target(first);
    counted("saved.target");
    keep(block);
    counted("saved.first");
    given("saved.get", block, BLOCK_GET_TEXT_RENDERING_PARAMS);
    keep(block);
    counted("saved.again");
    set_target(second);
    counted("saved.changed");
    keep(block);
    counted("saved.second");
    set_target(NULL);
    counted("saved.unset");
    keep(block);
    counted("saved.null");
    given("saved.null.get", block, BLOCK_GET_TEXT_RENDERING_PARAMS);
    release(block);
    counted("saved.released");
}

/* 描画先へ戻す。 */
static void restored(void) {
    void *block = made("restored.made", first), *empty = made("restored.empty", NULL);
    set_target(second);
    counted("restored.before");
    restore(block);
    counted("restored.after");
    given("restored.target", target, TARGET_GET_TEXT_RENDERING_PARAMS);
    restore(block);
    counted("restored.again");
    restore(empty);
    counted("restored.null");
    given("restored.null.target", target, TARGET_GET_TEXT_RENDERING_PARAMS);
    restore(block);
    release(block);
    counted("restored.block.released");
    set_target(NULL);
    counted("restored.unset");
    release(empty);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dstateparams");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    first = custom(1.4f);
    second = custom(2.2f);
    counted("start");
    alone();
    saved();
    restored();
    counted("end");
    release(first);
    release(second);
    release(writer);
    release(target);
    target_end("d2dstateparams");
    ExitProcess(42);
}
