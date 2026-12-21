import re, glob

def strip_noise(src):
    src = re.sub(r'//[^\n]*', '', src)
    dq = chr(34)
    bs = chr(92)
    src = re.sub(dq + r'(?:' + bs + r'.|[^' + dq + bs + r'])*' + dq, 'QQ', src)
    sq = chr(39)
    src = re.sub(sq + r'(?:' + bs + r'.|[^' + sq + bs + r'])' + sq, 'qq', src)
    return src

bad = []
for f in glob.glob('crates/sake/src/**/*.rs', recursive=True):
    src = strip_noise(open(f, encoding='utf-8', newline='').read())
    depth = 0
    for c in src:
        if c == '{':
            depth += 1
        elif c == '}':
            depth -= 1
        if depth < 0:
            break
    if depth != 0:
        bad.append((f, depth))
print('imbalanced:', bad if bad else 'none')
