/* 表示しないメニューの既定項目を、専用の口と MIIM_STATE の両方から変える。 */
#define OUT_HELD 512
#include "answer.h"
#include "user.h"

typedef enum { SET_DEFAULT, SET_STATE } Action;
typedef struct {
    Action action;
    UINT item;
    BOOL position;
    UINT state;
} OP;

enum { STEPS = 10, ROUNDS = 8, ITEMS = 3, FIRST = 10 };
#include "sequence.h"

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI SetMenuDefaultItem(HMENU menu, UINT item, UINT by_position);
IMPORT UINT WINAPI GetMenuDefaultItem(HMENU menu, UINT by_position, UINT flags);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const DWORD *info);
IMPORT BOOL WINAPI GetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, DWORD *info);

enum { MIIM_STATE = 1, MFS_DEFAULT = 0x1000, MFS_DISABLED = 3, GMDI_USEDISABLED = 1 };
static HMENU menu;

static void plan(OP *op) {
    op->action = roll(2) ? SET_DEFAULT : SET_STATE;
    op->position = (BOOL)roll(2);
    /* 末尾の一つ先も選ぶ。 */
    op->item = (op->position ? 0 : FIRST) + roll(ITEMS + 1);
    op->state = (roll(3) ? MFS_DEFAULT : 0) | (roll(2) ? MFS_DISABLED : 0);
}

static void fresh(void) {
    UINT i;
    menu = CreatePopupMenu();
    if (!menu) {
        ExitProcess(1);
    }
    for (i = 0; i < ITEMS; i++) {
        if (!AppendMenuA(menu, 0, FIRST + i, "item")) {
            ExitProcess(2);
        }
    }
    put("fresh\r\n");
}

static void run(const OP *op) {
    DWORD info[12] = {sizeof info, MIIM_STATE, 0, op->state};
    BOOL result;
    DWORD error;
    put(op->position ? "pos " : "id ");
    put_hex(op->item);
    if (op->action == SET_DEFAULT) {
        put(" default");
        SetLastError(MARK);
        result = SetMenuDefaultItem(menu, op->item, (UINT)op->position);
    } else {
        put(" state ");
        put_hex(op->state);
        SetLastError(MARK);
        result = SetMenuItemInfoA(menu, op->item, op->position, info);
    }
    error = GetLastError();
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
}

static UINT state_at(UINT i) {
    DWORD info[12] = {sizeof info, MIIM_STATE};
    if (!GetMenuItemInfoA(menu, i, TRUE, info)) {
        ExitProcess(3);
    }
    return info[3];
}

static void all(void) {
    UINT i;
    put(" states");
    for (i = 0; i < ITEMS; i++) {
        put(" ");
        put_hex(state_at(i));
    }
    put(" id=");
    put_hex(GetMenuDefaultItem(menu, FALSE, 0));
    put(" including-disabled=");
    put_hex(GetMenuDefaultItem(menu, FALSE, GMDI_USEDISABLED));
    put("\r\n");
}

static void drop(void) {
    if (!DestroyMenu(menu)) {
        ExitProcess(4);
    }
}

/* 先頭が無効な既定で、通常の照会だけが次の既定を返す列を縮める。 */
static BOOL skips_disabled(void) {
    return state_at(0) == (MFS_DEFAULT | MFS_DISABLED) &&
           GetMenuDefaultItem(menu, FALSE, GMDI_USEDISABLED) == FIRST &&
           GetMenuDefaultItem(menu, FALSE, 0) == FIRST + 1;
}

void entry(void) {
    begin("menurandom");
    play(ROUNDS);
    seed = 20251225;
    shrink(ROUNDS, skips_disabled);
    finish("menurandom");
}
