import sys; sys.path.insert(0, '.')
from model import *
frames, ref = load(sys.argv[1], sys.argv[2])
count = int(sys.argv[3]) if len(sys.argv) > 3 else None
base = dict(tilt_mode=sys.argv[4] if len(sys.argv) > 4 else 'iir')
keys = {'s': 0.625, 'p': 0.775, 'tilt': 0.3, 'beta': 0.9883, 'alpha': 0.9375}
P = dict(base, **keys)
best = err(run(frames, P, count), ref[:160 * (count or len(frames))])
print('start', round(best, 3))
step = {k: 0.05 for k in keys}
for it in range(60):
    improved = False
    for k in keys:
        for d in (step[k], -step[k]):
            Q = dict(P); Q[k] = P[k] + d
            e = err(run(frames, Q, count), ref[:160 * (count or len(frames))])
            if e > best + 1e-4:
                best, P, improved = e, Q, True
    if not improved:
        for k in step: step[k] /= 2
        if max(step.values()) < 1e-4: break
print(round(best, 3), {k: round(P[k], 4) for k in keys})
