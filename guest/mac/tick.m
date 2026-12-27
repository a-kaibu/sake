// 実行ループに足した繰り返しのタイマーは、操作を待っている間に時刻が過ぎると鳴る。3 回鳴ると止まる。SDK のヘッダは使わず、
// 使う形を自分で宣言する。
typedef double NSTimeInterval;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSTimer : NSObject
+ (NSTimer *)scheduledTimerWithTimeInterval:(NSTimeInterval)interval target:(id)target selector:(SEL)selector userInfo:(id)info repeats:(BOOL)repeats;
- (void)invalidate;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end

int printf(const char *, ...);
int fflush(void *);

@interface Counter : NSObject {
    int count;
}
- (void)tick:(NSTimer *)timer;
@end
@implementation Counter
- (void)tick:(NSTimer *)timer {
    printf("tick %d\n", ++count);
    fflush(0);
    if (count == 3) {
        [timer invalidate];
    }
}
@end

int main(void) {
    NSApplication *application = [NSApplication sharedApplication];
    [NSTimer scheduledTimerWithTimeInterval:0.1 target:[[Counter alloc] init] selector:@selector(tick:) userInfo:0 repeats:1];
    [application run];
    return 0;
}
