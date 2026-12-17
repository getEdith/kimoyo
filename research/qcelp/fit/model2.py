import math
from model import expand, lsp2lpc, BIAS, vq, load, err

def run2(frames, P):
    beta = P.get('beta', 0.9883); s = P.get('s', 0.625); p = P.get('p', 0.775); tilt = P.get('tilt', 0.3)
    alpha = P.get('alpha', 0.9375); block = P.get('block', 40)
    form = [0.0] * 10; fir = [0.0] * 10; iir = [0.0] * 10; tmem = 0.0; g = P.get('init', 0.0)
    out = []
    for fr in frames:
        pre = fr['pre']; ys = []; fs = []
        for sub in range(4):
            a = expand(fr['lpc'][sub], beta)
            pa = expand(fr['post_lpc'][sub], beta)
            z = expand(pa, s); q = expand(pa, p)
            for n in range(sub * 40, sub * 40 + 40):
                y = pre[n] + sum(a[i] * form[i] for i in range(10)); form = [y] + form[:9]
                e = y - sum(z[i] * fir[i] for i in range(10)); fir = [y] + fir[:9]
                f = e + sum(q[i] * iir[i] for i in range(10)); iir = [f] + iir[:9]
                t = f - tilt * tmem; tmem = f
                ys.append(y); fs.append(t)
        for b in range(0, 160, block):
            ein = sum(v * v for v in ys[b:b + block]); eout = sum(v * v for v in fs[b:b + block])
            tmp = math.sqrt(ein / eout) if eout > 0 else 1.0
            for v in fs[b:b + block]:
                g = alpha * g + (1 - alpha) * tmp
                out.append(v * g / 8192)
    return out
