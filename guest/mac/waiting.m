// 自前の AppKit の外の使い方: デリゲートの無いアプリの `run` は、イベントを待ち続ける。
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end

int main(void) {
    [[NSApplication sharedApplication] run];
    return 0;
}
