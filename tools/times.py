#!/usr/bin/env python3
"""Puts the computer's times into data/times.json.

    cargo test --release --test roads times -- --ignored --nocapture > times.txt
    python3 tools/times.py times.txt

A drive in which the computer went off says nothing about the road, so each time that
does not fit the other cars and tyres is replaced by what they lead one to expect.
"""
import json, math, statistics as st, sys

runs = {}
for l in open(sys.argv[1]):
    w = l.split()
    if w and w[0] == 'TIME':
        runs.setdefault(w[1], {}).setdefault(w[2], {})[w[3]] = [float(v) for v in w[4:8]]
table = json.load(open('data/times.json'))
for road, cars in runs.items():
    tyres = list(next(iter(cars.values())))
    out = {c: {t: [0] * 4 for t in tyres} for c in cars}
    part = lambda v: [v[1], v[2] - v[1], v[3] - v[2], v[0] - v[3]]       # the four sectors
    for k in range(4):
        x = {(c, t): math.log(part(cars[c][t])[k]) for c in cars for t in tyres}
        a, b = {c: 0 for c in cars}, {t: 0 for t in tyres}
        for _ in range(20):
            for c in cars: a[c] = st.median(x[c, t] - b[t] for t in tyres)
            for t in tyres: b[t] = st.median(x[c, t] - a[c] for c in cars)
        for c in cars:
            for t in tyres:
                fit = math.exp(a[c] + b[t])
                v = math.exp(x[c, t])
                if v > fit * 1.02:
                    print('%-16s %-7s %-12s sector %d: %.1f s, taken as %.1f' % (road, c, t, k + 1, v, fit))
                    v = fit
                out[c][t][k] = v
    r = lambda v: round(v, 1)
    table[road] = {c: {t: [r(sum(v)), r(v[0]), r(v[0] + v[1]), r(sum(v[:3]))] for t, v in l.items()} for c, l in out.items()}
known = json.load(open('data/courses.json'))
table = {k: v for k, v in table.items() if k.rsplit('-', 1)[0] in known}
json.dump(table, open('data/times.json', 'w'), indent=1)
