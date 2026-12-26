/* 一手ごとに既定値と名前付きの値を読み、型・長さ・書かれた範囲を比べる。 */
#define OUT_HELD 512
#define STEPS 16
#include "win.h"

typedef enum { BINARY, NUMBER, QUERY, SIZE_ONLY, REMOVE } Action;
typedef struct {
    Action action;
    DWORD name, size, data;
} OP;
#include "sequence.h"

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR klass, DWORD options,
                                   DWORD access, void *security, HANDLE *made, DWORD *disposition);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);

#define KEY_QUERY_SET_DELETE 0x10003u
#define USER ((HANDLE)0x80000001u)
#define CREATED_NEW_KEY 1
#define REG_BINARY 3
#define REG_DWORD 4

static HANDLE key;
static const char *const names[] = {NULL, "", "a", "A"};

static void fresh(void) {
    DWORD disposition = 0;
    key = NULL;
    if (RegCreateKeyExA(USER, "Software\\SakeRegRandom-8e3b7342-40bd-49eb-901d-24e968a318e4",
                        0, NULL, 0, KEY_QUERY_SET_DELETE, NULL, &key, &disposition) != 0) {
        ExitProcess(1);
    }
    if (disposition != CREATED_NEW_KEY) {
        RegCloseKey(key);
        ExitProcess(2);
    }
    put("fresh\r\n");
}

/* 空の名前で、作ったハンドル自身のキーだけを消す。 */
static void drop(void) {
    LONG deleted = RegDeleteKeyA(key, "");
    LONG closed = RegCloseKey(key);
    if (deleted || closed) {
        ExitProcess(3);
    }
}

static void plan(OP *op) {
    static const Action actions[] = {BINARY, NUMBER, QUERY, QUERY, REMOVE, SIZE_ONLY};
    op->action = actions[roll(6)];
    op->name = roll(4);
    op->size = roll(5);
    op->data = 0x31415900u | roll(256);
}

static void field(DWORD value) {
    put("/");
    put_hex(value);
}

static void query(LPCSTR name, DWORD size, BOOL only) {
    DWORD type = 0xaaaaaaaa, data = 0xcccccccc;
    LONG result = RegQueryValueExA(key, name, NULL, &type, only ? NULL : &data, &size);
    put_hex((DWORD)result);
    field(type);
    field(size);
    field(data);
}

static void run(const OP *op) {
    static const char *const labels[] = {"null", "empty", "a", "A"};
    LPCSTR name = names[op->name];
    put(labels[op->name]);
    if (op->action == REMOVE) {
        put(" delete=");
        put_hex((DWORD)RegDeleteValueA(key, name));
    } else if (op->action == QUERY || op->action == SIZE_ONLY) {
        BOOL only = op->action == SIZE_ONLY;
        put(only ? " size " : " query ");
        put_hex(op->size);
        put("=");
        query(name, op->size, only);
    } else {
        DWORD size = op->action == NUMBER ? sizeof(DWORD) : op->size;
        DWORD type = op->action == NUMBER ? REG_DWORD : REG_BINARY;
        put(type == REG_DWORD ? " dword " : " binary ");
        put_hex(size);
        field(op->data);
        put("=");
        put_hex((DWORD)RegSetValueExA(key, name, 0, type, &op->data, size));
    }
}

static void all(void) {
    put(" default=");
    query(NULL, sizeof(DWORD), FALSE);
    put(" a=");
    query("a", sizeof(DWORD), FALSE);
    put("\r\n");
}

void entry(void) {
    begin("regrandom");
    play(4);
    finish("regrandom");
}
