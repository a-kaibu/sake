/*
 * mciSendCommandA/W の引数の構造体。欄を一つずつ番地の幅の語 (WORD_PTR) の並びで持ち、呼ぶときに命令の構造体の形にする。
 * 32 ビットでは並びがそのまま構造体。x64 の構造体は 1 バイト詰めで、DWORD_PTR・ポインタ・ハンドルの欄だけが 8 バイト。
 */
typedef __SIZE_TYPE__ WORD_PTR;

#ifdef _WIN64
/* 命令の構造体の欄の並び (P は番地の幅、D は 4 バイト)。 */
static const char *mci_layout(UINT msg) {
    switch (msg) {
    case 0x803:
        return "PDPPP";
    case 0x806:
    case 0x80B:
    case 0x80D:
        return "PDD";
    case 0x807:
        return "PD";
    case 0x814:
        return "PPDD";
    case 0x841:
        return "PPDP";
    case 0x842:
    case 0x843:
        return "PDDDD";
    default:
        return "P";
    }
}

/* 欄の並びと構造体のバイトの間で値を写す。to_block なら並びから構造体へ。 */
static void mci_copy(unsigned char *block, const char *fields, WORD_PTR *slots, int to_block) {
    int at = 0;
    int i;
    for (i = 0; fields[i] != 0; i++) {
        int size = fields[i] == 'P' ? 8 : 4;
        int k;
        if (!to_block) {
            slots[i] = 0;
        }
        for (k = 0; k < size; k++) {
            if (to_block) {
                block[at + k] = (unsigned char)(slots[i] >> (8 * k));
            } else {
                slots[i] |= (WORD_PTR)block[at + k] << (8 * k);
            }
        }
        at += size;
    }
}
#endif

/* 欄の並び `slots` を命令 `msg` の構造体にして `send` を呼び、書き戻された欄を並びに戻す。`slots` が NULL なら NULL を渡す。 */
static DWORD mci_call(DWORD(WINAPI *send)(UINT, UINT, WORD_PTR, void *), UINT device, UINT msg, DWORD flags, WORD_PTR *slots) {
#ifdef _WIN64
    unsigned char block[64];
    const char *fields = mci_layout(msg);
    DWORD result;
    DWORD error;
    if (slots == NULL) {
        return send(device, msg, flags, NULL);
    }
    mci_copy(block, fields, slots, 1);
    result = send(device, msg, flags, block);
    error = GetLastError();
    mci_copy(block, fields, slots, 0);
    SetLastError(error);
    return result;
#else
    return send(device, msg, flags, slots);
#endif
}
