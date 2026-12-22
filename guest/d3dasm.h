/* D3DDisassemble に渡す、本体の語の並びの組み立てと、答えの文の書き出し。 */
#ifndef SAKE_GUEST_D3DASM_H
#define SAKE_GUEST_D3DASM_H

#include "dxbc.h"

IMPORT DWORD WINAPI D3DDisassemble(const void *data, DWORD size, DWORD flags, const char *comments, void **blob);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef void *(WINAPI *POINTER)(void *self);
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

#define COUNT_OF(array) (sizeof(array) / sizeof(array)[0])

/* 本体の始まり: 空の入力と出力の署名の後ろ。 */
enum { CODE = 21, ROOM = 4096 };

/* 組み立てている入れ物。 */
static DWORD box[ROOM];
static DWORD used;

static inline void begin(DWORD version) {
    static const DWORD HEAD[CODE] = {
        0x43425844, 0, 0, 0, 0, 1, 0, 3, 44, 60, 76, 0x4E475349, 8, 0, 8, 0x4E47534F, 8, 0, 8, 0x58454853, 0,
    };
    DWORD i;
    for (i = 0; i < CODE; i++) {
        box[i] = HEAD[i];
    }
    box[CODE] = version;
    used = CODE + 2;
}

static inline void word(DWORD value) {
    box[used++] = value;
}

/* 命令 `token` と、引数の `count` 語。長さは語の数から決める。 */
static inline void emit(DWORD token, const DWORD *words, DWORD count) {
    DWORD i;
    word(token | (count + 1) << 24);
    for (i = 0; i < count; i++) {
        word(words[i]);
    }
}

/* 組み立てた入れ物を閉じて、大きさを返す。 */
static inline DWORD finish(void) {
    box[CODE + 1] = used - CODE;
    box[CODE - 1] = (used - CODE) * 4;
    box[6] = used * 4;
    seal(box);
    return box[6];
}

static inline void put_bytes(const void *bytes, DWORD size) {
    DWORD written = 0;
    WriteFile(out, bytes, size, &written, NULL);
}

/* `data` を逆アセンブルした答えと文を書く。 */
static inline void show(const char *name, const void *data, DWORD size, DWORD flags, const char *comments) {
    void *blob = (void *)1;
    DWORD result;
    put("== ");
    put(name);
    put(" ");
    put_hex(flags);
    put(" ");
    SetLastError(1234);
    result = D3DDisassemble(data, size, flags, comments, &blob);
    put_hex(result);
    put(" ");
    put_hex(GetLastError());
    put(blob == NULL ? " null\n" : blob == (void *)1 ? " kept\n" : "\n");
    if (blob > (void *)1) {
        put_bytes(SLOT(POINTER, blob, 3)(blob), SLOT(COUNT, blob, 4)(blob));
        SLOT(COUNT, blob, 2)(blob);
        put("|\n");
    }
}

/* 組み立てた本体だけの文を書く。 */
static inline void show_code(const char *name, DWORD flags) {
    show(name, box, finish(), flags, NULL);
}

#endif
