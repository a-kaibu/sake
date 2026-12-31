/* 復号の関数を渡したとき。 */
#include "fdicopy.h"

static DWORD decrypt_stop_kind;
static int decrypt_answer;
static BYTE decrypt_mask;

/* FDIDECRYPT は、種類と pvUser の後が種類ごとの欄。指す先は中身の指紋を出す。 */
typedef struct {
    DWORD kind;
    void *user;
    union {
        struct {
            BYTE *reserve;
            WORD length;
            WORD set;
            WORD cabinet;
        } cabinet;
        struct {
            BYTE *reserve;
            WORD length;
            WORD folder;
        } folder;
        struct {
            BYTE *reserve;
            WORD length;
            BYTE *data;
            WORD count;
            DWORD split;
            WORD partial;
        } block;
    } u;
} DECRYPT;

static int CDECL decrypt(void *asked) {
    DECRYPT *about = asked;
    DWORD kind = about->kind;
    add_text("decrypt");
    note("kind", kind);
    note("user", (DWORD)(__SIZE_TYPE__)about->user);
    BYTE *first = about->u.cabinet.reserve;
    DWORD length = about->u.cabinet.length;
    note("length", length);
    note("reserve", first == NULL ? 0 : hash_of(first, length));
    if (kind == 0) {
        note("set", about->u.cabinet.set);
        note("cabinet", about->u.cabinet.cabinet);
    } else if (kind == 1) {
        note("folder", about->u.folder.folder);
    } else {
        BYTE *data = about->u.block.data;
        DWORD count = about->u.block.count;
        note("count", count);
        note("data", hash_of(data, count));
        note("split", about->u.block.split);
        note("partial", about->u.block.partial);
        data[0] ^= decrypt_mask;
    }
    finish();
    return kind == decrypt_stop_kind ? decrypt_answer : 1;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdidecrypt: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    /* 復号の関数と旗を渡す。 */
    static const DWORD ANSWERS[][3] = {{9, 0, 0}, {9, 0, 0xff}, {0, 0, 0}, {1, 0, 0}, {2, 0, 0}, {0, -1, 0}, {1, -1, 0}, {2, -1, 0}, {0, 2, 0}};
    for (int reserved = 0; reserved < 2; reserved++) {
        for (int at = 0; at < 9; at++) {
            add_text("== decrypt ");
            add_number((DWORD)(reserved * 16 + at));
            finish();
            used = 0;
            handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
            defaults();
            header_reserve = reserved ? 6 : 0;
            folder_reserve = reserved ? 3 : 0;
            data_reserve = reserved ? 5 : 0;
            build(LITTLE, 2, FEW, 5);
            copy_flags = 5;
            decrypt_with = decrypt;
            decrypt_stop_kind = ANSWERS[at][0];
            decrypt_answer = (int)ANSWERS[at][1];
            decrypt_mask = (BYTE)ANSWERS[at][2];
            run("decrypt");
            ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
        }
    }
    /* "CK" を壊したブロックを、復号の関数が直す場合と直さない場合。 */
    for (int at = 0; at < 2; at++) {
        add_text("== locked ");
        add_number((DWORD)at);
        finish();
        used = 0;
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        defaults();
        sum_mode = NO_SUM;
        build(SMALL_ZIP, 1, TWO, 2);
        sum_mode = 0;
        image[(image[36] | image[37] << 8) + 8] ^= 0xff;
        copy_flags = 0;
        decrypt_with = decrypt;
        decrypt_stop_kind = 9;
        decrypt_mask = at == 0 ? 0xff : 0;
        run("locked");
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    /* 同じまとまりを読み直すときと、まとまりを行き来するときの知らせ。 */
    static const FILE_PLAN WANDER[] = {{0, 0x180, 16, "later", 0}, {0, 16, 16, "earlier", 0}, {1, 0, 16, "other", 0}, {0, 16, 16, "back", 0}, {0, 0, 16, "again", 0}};
    add_text("== wander");
    finish();
    used = 0;
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    defaults();
    header_reserve = 2;
    folder_reserve = 3;
    data_reserve = 5;
    build(LITTLE, 2, WANDER, 5);
    decrypt_with = decrypt;
    decrypt_stop_kind = 9;
    decrypt_mask = 0;
    run("wander");
    ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    put("fdidecrypt: end\r\n");
    ExitProcess(42);
}
