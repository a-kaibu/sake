#include "internal.h"

/* ---- C++ の例外の、x86 (cxx.c) と x64 (cxx64.c) で同じ部分 ------------------------------------------ */

#define CXX_EXCEPTION 0xE06D7363u
#define CXX_MAGIC 0x19930520u
#define CXX_MAGIC_LAST 0x19930522u
#define CXX_PURE_MAGIC 0x01994000u
#define LONGJUMP_EXCEPTION 0x80000026u
#define BREAKPOINT_EXCEPTION 0x80000003u
#define PURE_CALL_EXCEPTION 0xC0000002u
#define EXCEPTION_NONCONTINUABLE 1u
#define NO_STATE (-1)

/* 型の名札 (type_info)。名前は 0 で終わる飾りつきの名前。 */
typedef struct {
    const void *vftable;
    void *plain_name;
    char name[];
} TypeInfo;

/* 投げた物の中の、捕まえる型の部分の位置 (物からの差、仮想基底の表の位置、表の中の位置)。 */
typedef struct {
    int offset;
    int table;
    int entry;
} Place;

/* 投げる型の印 (CatchableType)。 */
#define TYPE_SIMPLE 1u
#define TYPE_BY_REFERENCE_ONLY 2u
#define TYPE_HAS_VIRTUAL_BASE 4u
/* 投げた物の修飾 (const・volatile・__unaligned) と catch の修飾は同じ番号。 */
#define QUALIFIERS 7u
#define THROWN_PURE 8u
/* catch の印。 */
#define CATCH_REFERENCE 8u
#define CATCH_ONLY_CXX 0x40u
/* 関数の印 (FunctionInfo の flags)。 */
#define FUNCTION_ONLY_CXX 1u

typedef struct {
    int outer;
#ifdef _WIN64
    DWORD action;
#else
    void *action;
#endif
} Unwind;

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const __UINTPTR_TYPE__ *arguments);

__attribute__((noreturn)) void __cdecl terminate(void) __asm__("?terminate@@YAXXZ");
void __cdecl terminate(void) {
    abort();
}

/* C++ の例外が後始末から漏れたら terminate。他の例外は外へ探し続ける。 */
static int escaped(DWORD code) {
    if (code == CXX_EXCEPTION) {
        terminate();
    }
    return 0;
}

static void *place_in(void *object, const Place *place) {
    char *at = (char *)object + place->offset;
    if (place->table >= 0) {
        const char *table = *(const char *const *)((char *)object + place->table);
        at += place->table + *(const int *)(table + place->entry);
    }
    return at;
}

/* catch (...) か。 */
static int catches_all(const TypeInfo *wanted) {
    return wanted == NULL || wanted->name[0] == 0;
}

static int same_type(const TypeInfo *a, const TypeInfo *b) {
    const char *p = a->name;
    const char *q = b->name;
    if (a == b) {
        return 1;
    }
    while (*p != 0 && *p == *q) {
        p++;
        q++;
    }
    return *p == *q;
}

/* 印 `adjectives` の `catch (wanted)` が、投げた物の型の一つ `given` (印 `properties`) を受けるか。 */
static int catches(const TypeInfo *wanted, DWORD adjectives, const TypeInfo *given, DWORD properties, DWORD thrown) {
    if (catches_all(wanted)) {
        return 1;
    }
    if (!same_type(wanted, given)) {
        return 0;
    }
    if ((properties & TYPE_BY_REFERENCE_ONLY) != 0 && (adjectives & CATCH_REFERENCE) == 0) {
        return 0;
    }
    return (thrown & QUALIFIERS & ~adjectives) == 0;
}

/* ---- 型の名札と、純粋仮想関数 ------------------------------------------------------------------ */

#ifdef _WIN64
#define METHOD
#define TYPE_INFO_DESTROY "??1type_info@@UEAA@XZ"
#else
#define METHOD __thiscall
#define TYPE_INFO_DESTROY "??1type_info@@UAE@XZ"
#endif

/* type_info の仮想関数の表 (片付けて、印があれば解放する関数)。 */
static void *METHOD type_info_delete(TypeInfo *self, unsigned int flags);
static const void *const type_info_table[1] = {(const void *)type_info_delete};

/* type_info::name が作った名前 (無ければ NULL) を解放する。 */
void METHOD type_info_destroy(TypeInfo *self) __asm__(TYPE_INFO_DESTROY);
void METHOD type_info_destroy(TypeInfo *self) {
    self->vftable = type_info_table;
    free(self->plain_name);
}

static void *METHOD type_info_delete(TypeInfo *self, unsigned int flags) {
    type_info_destroy(self);
    if ((flags & 1u) != 0) {
        free(self);
    }
    return self;
}

int _purecall(void) {
    RaiseException(PURE_CALL_EXCEPTION, EXCEPTION_NONCONTINUABLE, 0, NULL);
    return 0;
}
