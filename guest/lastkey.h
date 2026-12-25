/*
 * 最後の入力の機器を決める手順。UIS_INITIALIZE (WM_CHANGEUISTATE) の既定の処理は、最後の入力がキーボードかで変わる。測る機械の直前の
 * 操作に依らないように、割り当ての無い仮想キー 0xE8 を押して離し、自分に届いた分は捨てる。マウスは、画面の左上の隅へ動かす。
 * guest/input.h の宣言は guest/winlog.h と重なるので、要る分だけをここで宣言する。
 */
#ifndef SAKE_GUEST_LASTKEY_H
#define SAKE_GUEST_LASTKEY_H

/* INPUT: 種類と、KEYBDINPUT (仮想キー・旗) か MOUSEINPUT (dx・dy・データ・旗) の 6 語。 */
typedef struct {
    DWORD type;
    DWORD words[6];
} RAW_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, RAW_INPUT *inputs, int size);

static inline void send_raw(DWORD type, int word, DWORD value, DWORD flags) {
    RAW_INPUT input = {0, {0, 0, 0, 0, 0, 0}};
    input.type = type;
    input.words[word] = value;
    input.words[type == 1 ? 1 : 3] = flags;
    put_value("sent", SendInput(1, &input, sizeof(input)));
    put("\r\n");
}

static inline void last_key(void) {
    MSG msg;
    send_raw(1, 0, 0xE8u, 0);
    send_raw(1, 0, 0xE8u, 2);
    Sleep(200);
    while (PeekMessageA(&msg, NULL, 0x0100u, 0x0109u, PM_REMOVE)) {
    }
}

static inline void mouse_corner(void) {
    send_raw(0, 0, 0, 0x8001u);
    Sleep(200);
}
#endif
