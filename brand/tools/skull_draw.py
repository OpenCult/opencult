import sys, json, math
import numpy as np
out = sys.argv[1]
AR = 1.16  # height / width, from the reference (1008/850 ~ 1.19)
def inside_ellipse(x, y, cx, cy, rx, ry): return ((x-cx)/rx)**2 + ((y-cy)/ry)**2 <= 1
def rrect(x, y, x0, y0, x1, y1, r):
    if not (x0 <= x <= x1 and y0 <= y <= y1): return False
    cx = min(max(x, x0+r), x1-r); cy = min(max(y, y0+r), y1-r)
    return (x-cx)**2 + ((y-cy))**2 <= r*r
def silhouette(x, y):
    return (inside_ellipse(x, y, .5, .36, .5, .36) or
            inside_ellipse(x, y, .5, .585, .475, .1) or
            jaw(x, y))
def jaw(x, y):
    if not (.55 <= y <= 1.0): return False
    # tapers from the cheekbones to a rounded chin
    k = (y - .55) / .45
    half = .35 - .08 * k ** 1.6
    if abs(x - .5) > half: return False
    # round the two bottom corners
    if y > .9:
        cx = .5 + (half - .1) * (1 if x > .5 else -1)
        if abs(x - .5) > half - .1 and (x - cx) ** 2 + (y - .9) ** 2 > .1 ** 2: return False
    return True
def eye(x, y):
    for cx in (.29, .71):
        if inside_ellipse(x, y, cx, .48, .135, .085): return True
    return False
def nose(x, y):
    if not (.535 <= y <= .675): return False
    half = (y - .535) / .14 * .085 + .012
    if abs(x - .5) > half: return False
    # notch at the bottom centre
    if y > .635 and abs(x - .5) < (y - .635) / .04 * .022: return False
    return True
def mouth(x, y):  # the dark band behind the teeth
    return .73 <= y <= .83 and .25 <= x <= .75
def tooth(x, y, cols):
    if not (.755 <= y <= .81 and .28 <= x <= .72): return False
    n = 6
    pos = (x - .28) / (.44 / n)
    return (pos % 1) < 0.78
B4 = np.array([[0,8,2,10],[12,4,14,6],[3,11,1,9],[15,7,13,5]])/16 + 1/32
res = {}
for cols in (48, 36, 26, 20):
    rows = round(cols * AR)
    S = np.zeros((rows, cols), dtype=int)
    FEAT = np.zeros((rows, cols), dtype=int)
    m = np.zeros((rows, cols), dtype=bool)
    for r in range(rows):
        for c in range(cols):
            x = (c + .5) / cols; y = (r + .5) / rows
            m[r, c] = silhouette(x, y)
    def interior(a):
        p = np.pad(a, 1)
        return a & p[:-2,1:-1] & p[2:,1:-1] & p[1:-1,:-2] & p[1:-1,2:]
    edge = m & ~interior(m)
    inner = m & ~edge
    near = inner & ~interior(inner)
    for r in range(rows):
        for c in range(cols):
            if not m[r, c]: continue
            x = (c + .5) / cols; y = (r + .5) / rows
            if eye(x, y) or nose(x, y):
                S[r, c] = 2; FEAT[r, c] = 1; continue
            if mouth(x, y):
                S[r, c] = 0 if tooth(x, y, cols) else 2
                FEAT[r, c] = 0 if tooth(x, y, cols) else 1
                continue
            if edge[r, c]: S[r, c] = 2; continue
            # light from above: brightest at the crown highlight, darker toward edges and down
            d = math.hypot((x - .5) * 1.0, (y - .22) * 1.1)
            t = min(.82, max(0, (d - .16) / .58) ** 1.5)
            # the jaw sits in shadow under the cheekbones, but keep it airy
            if y > .66: t = min(.82, t * .9 + .05)
            # darken rings around the sockets and under the cheekbones
            for cx in (.29, .71):
                if inside_ellipse(x, y, cx, .48, .17, .12): t = max(t, .7)
            # near the outline it gets dense, like the reference
            if near[r, c]: t = max(t, .8)
            h = ((c * 73856093) ^ (r * 19349663) ^ (cols * 83492791)) % 1000 / 1000
            thr = 0.55 * B4[r % 4, c % 4] + 0.45 * h
            if S[r, c] == 0 and t > thr: S[r, c] = 1
    S = np.maximum(S, S[:, ::-1])
    FEAT = np.maximum(FEAT, FEAT[:, ::-1])
    res[str(cols)] = {'rows': rows, 'cols': cols, 'state': S.tolist(), 'feat': FEAT.tolist(), 'mask': m.astype(int).tolist()}
json.dump(res, open(out, 'w')); print('ok')
