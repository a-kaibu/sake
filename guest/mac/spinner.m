// 回る形の `NSProgressIndicator`: `setStyle:` が持つものと、変えないもの。順は kikizake `mac/objc/appkit-spinner.m` と同じで、
// 読み上げと大きさは出さない。SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
@end
@interface NSProgressIndicator : NSView
- (NSUInteger)style;
- (void)setStyle:(NSUInteger)style;
- (BOOL)isIndeterminate;
- (void)setIndeterminate:(BOOL)flag;
- (double)doubleValue;
- (void)setDoubleValue:(double)value;
- (double)minValue;
- (double)maxValue;
- (void)startAnimation:(id)sender;
- (void)stopAnimation:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSProgressIndicator *made) {
    printf("%s: style %lu indeterminate %d value %.17g in %.17g %.17g\n", step, [made style], [made isIndeterminate],
           [made doubleValue], [made minValue], [made maxValue]);
}

int main(void) {
    [NSApplication sharedApplication];
    NSProgressIndicator *made = [[NSProgressIndicator alloc] initWithFrame:(NSRect){20, 250, 32, 32}];
    show("made", made);
    [made setStyle:1];
    show("spinning", made);
    [made startAnimation:made];
    show("started", made);
    [made setDoubleValue:30];
    show("value 30", made);
    [made setIndeterminate:0];
    show("determinate", made);
    [made setDoubleValue:40];
    show("value 40", made);
    [made setIndeterminate:1];
    [made stopAnimation:made];
    show("stopped", made);
    [made setStyle:0];
    show("bar again", made);
    return 0;
}
