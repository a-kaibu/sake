// 自前の AppKit の外の使い方: 下の部品を持ったままの部品を解放する。
typedef struct {
    double x, y, width, height;
} NSRect;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (void)release;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end

int main(void) {
    NSView *outer = [[NSView alloc] initWithFrame:(NSRect){0, 0, 10, 10}];
    [outer addSubview:[[NSView alloc] initWithFrame:(NSRect){0, 0, 5, 5}]];
    [outer release];
    return 0;
}
