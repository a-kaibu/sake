/* ---- ディレクトリとファイルの名前の変更 (_mkdir・remove) ----------------------------------- */

/* msvcrt の _mkdir と同じ: CreateDirectoryA で作り、成功は 0。NULL は空の名前と同じ。失敗は OS のエラーを errno へ写して -1。 */
int _mkdir(const char *name) {
    if (!CreateDirectoryA(name != NULL ? name : "", NULL)) {
        map_os_error(GetLastError());
        return -1;
    }
    return 0;
}

/* msvcrt の remove と同じ: DeleteFileA で消し、成功は 0。NULL は空の名前と同じ。失敗は OS のエラーを errno へ写して -1。 */
int remove(const char *name) {
    if (!DeleteFileA(name != NULL ? name : "")) {
        map_os_error(GetLastError());
        return -1;
    }
    return 0;
}
