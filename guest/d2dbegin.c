/*
 * Direct2D の BeginDraw と EndDraw の間の決まりの縦断シナリオ。
 *
 * 方法を文字で並べ、EndDraw と Flush の答えと、返る印 (tag) を書く。
 * B: BeginDraw、E: EndDraw、F: Flush、P: PushAxisAlignedClip、O: PopAxisAlignedClip、C: Clear、R: FillRectangle、X: 別の描画先のブラシの
 * FillRectangle、T: 次の印を付ける、S: SaveDrawingState、L: RestoreDrawingState、Z: 大きさの変更、M: 行列、Q: 誤った種類の切り抜き。
 */
#include "d2dtarget.h"

static void *target;
static void *brush;
static void *stranger;
static void *block;

static void step(char letter, DWORD *tag) {
    static const DWORD place[4] = {ONE, ONE, TEN, TEN};
    static const DWORD color[4] = {ONE, HALF, ZERO, ONE};
    static const DWORD size[2] = {64, 48};
    static const DWORD flat[6] = {ZERO, ZERO, ZERO, ZERO, ZERO, ZERO};
    DWORD got[5];
    fill(got, 5);
    switch (letter) {
    case 'B':
        begin(target);
        break;
    case 'E':
    case 'F':
        line(letter == 'E' ? "  end" : "  flush", SLOT(CALL2, target, letter == 'E' ? TARGET_END_DRAW : TARGET_FLUSH)(target, (DWORD)&got[0], (DWORD)&got[2]));
        words("  tags", got, 5);
        break;
    case 'P':
        SLOT(CALL2, target, TARGET_PUSH_AXIS_ALIGNED_CLIP)(target, (DWORD)place, 0);
        break;
    case 'Q':
        SLOT(CALL2, target, TARGET_PUSH_AXIS_ALIGNED_CLIP)(target, (DWORD)place, 7);
        break;
    case 'O':
        SLOT(CALL0, target, TARGET_POP_AXIS_ALIGNED_CLIP)(target);
        break;
    case 'C':
        SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)color);
        break;
    case 'R':
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)brush);
        break;
    case 'X':
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)stranger);
        break;
    case 'T':
        *tag += 1;
        SLOT(CALL4, target, TARGET_SET_TAGS)(target, *tag, 0, 0x100u + *tag, 0);
        break;
    case 'S':
        SLOT(CALL1, target, TARGET_SAVE_DRAWING_STATE)(target, (DWORD)block);
        break;
    case 'L':
        SLOT(CALL1, target, TARGET_RESTORE_DRAWING_STATE)(target, (DWORD)block);
        break;
    case 'Z':
        line("  resize", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)size));
        break;
    case 'M':
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)flat);
        break;
    default:
        break;
    }
}

static void sequence(const char *letters) {
    DWORD tag = 0, i;
    target = target_new();
    brush = UNTOUCHED;
    {
        static const DWORD color[4] = {ONE, HALF, ZERO, ONE};
        SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)color, 0, (DWORD)&brush);
    }
    put("sequence ");
    put(letters);
    put("\r\n");
    for (i = 0; letters[i] != 0; i++) {
        step(letters[i], &tag);
    }
    SLOT(CALL0, brush, SOLID_RELEASE)(brush);
    SLOT(CALL0, target, TARGET_RELEASE)(target);
}

/* 描画の状態を写して戻す。 */
static void saved(void) {
    static const DWORD matrix[6] = {TWO, ONE, ZERO, FOUR, TEN, ONE};
    DWORD got[13], pass;
    target = target_new();
    for (pass = 0; pass < 2; pass++) {
        if (pass == 1) {
            begin(target);
        }
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)matrix);
        SLOT(CALL1, target, TARGET_SET_ANTIALIAS_MODE)(target, 1);
        SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, 2);
        SLOT(CALL4, target, TARGET_SET_TAGS)(target, 5, 6, 7, 8);
        SLOT(CALL1, target, TARGET_SAVE_DRAWING_STATE)(target, (DWORD)block);
        fill(got, 13);
        SLOT(CALL1, block, BLOCK_GET_DESCRIPTION)(block, (DWORD)got);
        words("saved", got, 13);
        got[0] = 0;
        got[1] = 3;
        got[2] = 9;
        got[8] = ENDLESS;
        SLOT(CALL1, block, BLOCK_SET_DESCRIPTION)(block, (DWORD)got);
        SLOT(CALL1, target, TARGET_RESTORE_DRAWING_STATE)(target, (DWORD)block);
        line("restored.antialias", SLOT(CALL0, target, TARGET_GET_ANTIALIAS_MODE)(target));
        line("restored.text", SLOT(CALL0, target, TARGET_GET_TEXT_ANTIALIAS_MODE)(target));
        fill(got, 13);
        SLOT(CALL2, target, TARGET_GET_TAGS)(target, (DWORD)&got[0], (DWORD)&got[2]);
        words("restored.tags", got, 5);
        fill(got, 13);
        SLOT(CALL1, target, TARGET_GET_TRANSFORM)(target, (DWORD)got);
        words("restored.transform", got, 7);
        /* 知らない滑らかさの番号を戻す。 */
        SLOT(CALL1, block, BLOCK_GET_DESCRIPTION)(block, (DWORD)got);
        got[0] = 7;
        got[1] = 9;
        SLOT(CALL1, block, BLOCK_SET_DESCRIPTION)(block, (DWORD)got);
        SLOT(CALL1, target, TARGET_RESTORE_DRAWING_STATE)(target, (DWORD)block);
        line("unknown.antialias", SLOT(CALL0, target, TARGET_GET_ANTIALIAS_MODE)(target));
        line("unknown.text", SLOT(CALL0, target, TARGET_GET_TEXT_ANTIALIAS_MODE)(target));
        if (pass == 1) {
            line("saved.end", end(target));
        }
    }
    release_line("saved.release", target);
}

void entry(void) {
    static const char *const sequences[] = {
        "BE", "E", "EE", "BEE", "BBE", "BBEBE", "F", "FBE", "BFE", "BFFE", "RBE", "REBE", "RFBE", "CBE", "PBE", "OBE", "OBOE",
        "BPE", "BPEBE", "BPOE", "BOE", "BOEBE", "BPPOE", "BPOOE", "BPFE", "BPFOE", "BOFE", "BOFBE", "BPEBOE",
        "BTRTE", "BTOTE", "BTOTRTFTE", "BTOTFTE", "TBTPTE", "TRTBTE", "TETE", "BTXTE", "BTXTFTE", "BTXTOTE", "BTOTXTE", "XBE",
        "BSE", "BLE", "SBE", "LBE", "BPSE", "BPLE", "BPSOE", "BPLOE", "BZE", "BPZE", "BPZOE", "BRZE", "ZBE", "BOZE", "BMRE", "BMPOE", "BQE", "BQOE", "BPCOE", "BCE",
        "BRFRE", "BXBE", "BOBE", "BBPE", "BBPOE", "BBFE", "BXFBE", "OEBE", "OFE", "PEBE", "PBOE",
        "BXPFE", "BXPFOE", "BPXOFE", "BPXOFOE", "BPXFE", "BXPOFE", "BQPFE", "BQPFOE",
    };
    static const DWORD color[4] = {ONE, HALF, ZERO, ONE};
    void *second;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dbegin");
    second = target_new();
    SLOT(CALL3, second, TARGET_CREATE_SOLID_COLOR_BRUSH)(second, (DWORD)color, 0, (DWORD)&stranger);
    SLOT(CALL3, factory, FACTORY_CREATE_DRAWING_STATE_BLOCK)(factory, 0, 0, (DWORD)&block);
    for (i = 0; i < sizeof sequences / sizeof sequences[0]; i++) {
        sequence(sequences[i]);
    }
    saved();
    release_line("block.release", block);
    release_line("stranger.release", stranger);
    release_line("second.release", second);
    target_end("d2dbegin");
    ExitProcess(42);
}
