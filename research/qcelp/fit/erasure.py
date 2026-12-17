import array, math, sys
FULL = [0.10,-0.65,-0.59,0.12,1.10,0.34,-1.34,1.57,1.04,-0.84,-0.34,-1.15,0.23,-1.01,0.03,0.45,-1.01,-0.16,-0.59,0.28,-0.45,1.34,-0.67,0.22,0.61,-0.29,2.26,-0.26,-0.55,-1.79,1.57,-0.51,-2.20,-0.93,-0.37,0.60,1.18,0.74,-0.48,-0.95,-1.81,1.11,0.36,-0.52,-2.15,0.78,-1.12,0.39,-0.17,-0.47,-2.23,0.19,0.12,-0.98,-1.42,1.30,0.54,-1.27,0.21,-0.12,0.39,-0.48,0.12,1.28,0.06,-1.67,0.82,-1.02,-0.79,0.55,-0.44,0.48,-0.20,-0.53,0.08,-0.61,0.11,-0.70,-1.57,-1.68,0.20,-0.56,-0.74,0.78,0.33,-0.63,-1.73,-0.02,-0.75,-0.53,-1.46,0.77,0.66,-0.29,0.09,-0.75,0.65,1.19,-0.43,0.76,2.33,0.98,1.25,-1.56,-0.27,0.78,-0.09,1.70,1.76,1.43,-1.48,-0.07,0.27,-1.36,0.05,0.27,0.18,1.39,2.04,0.07,-1.84,-1.97,0.52,-0.03,0.78,-1.89,0.08,-0.65]
a = array.array('f'); a.frombytes(open(sys.argv[1],'rb').read())
out = [x * 8192 for x in a]
tprev = 0.0; cprev = 0.0; gmem = 0.0
for f in range(len(out) // 160):
    o = out[f*160:(f+1)*160]
    best = None
    for target in [x / 1000 for x in range(200, 3000)]:
        pass
    def recon(target, gmem0):
        g = gmem0; cd = []; cp = cprev
        for n in range(160):
            g = 0.9375 * g + 0.0625 * target
            t = o[n] / g
            v = t + 0.3 * cp; cd.append(v); cp = v
        return cd, g
    lo, hi = 0.2, 5.0
    for it in range(60):
        m1 = lo + (hi - lo) / 3; m2 = hi - (hi - lo) / 3
        def mismatch(target):
            cd, _ = recon(target, gmem)
            ts = []; cp = cprev
            for v in cd: ts.append(v - 0.3 * cp); cp = v
            return abs(math.sqrt(sum(v*v for v in cd) / sum(v*v for v in ts)) - target)
        if mismatch(m1) < mismatch(m2): hi = m2
        else: lo = m1
    target = (lo + hi) / 2
    cd, gmem = recon(target, gmem)
    cprev = cd[-1]
    fits = []
    for seg in range(0, 160, 40):
        best = None
        for I in range(128):
            v = [FULL[(n - I) % 128] for n in range(seg, seg + 40)]
            x = cd[seg:seg + 40]
            gain = sum(p*q for p, q in zip(v, x)) / sum(p*p for p in v)
            res = sum((x[i] - gain*v[i])**2 for i in range(40)) / sum(xx*xx for xx in x)
            if best is None or res < best[0]: best = (res, I, gain)
        fits.append((round(best[0], 6), best[1], round(best[2], 4)))
    print(f, round(target, 5), fits)
