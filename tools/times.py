#!/usr/bin/env python3
"""Puts the computer's times into the folders of the roads and cars.

    cargo test --release --test roads times -- --ignored --nocapture > times.txt
    python3 tools/times.py times.txt

For a road without times put FLICK_UNTIMED=1 FLICK_ROADS=its_name before the first command,
for a new car FLICK_CARS=its_name; with FLICK_RAIN=1 the road is wet.

A drive in which the computer went off says nothing about the road, so each time that
does not fit the other cars and tyres is replaced by what they lead one to expect.
Cars that were not driven keep their times.

A time goes where the car and road have one already. A new road keeps those of all cars in its
own times.json; a new car keeps those on all older roads in its own: nothing else changes.
"""
import glob, json, math, os, statistics as st, subprocess, sys

# The tables are packed; they are open only while this works.
bundle = lambda what: subprocess.run(['cargo', 'run', '-q', '--release', '--example', 'bundle', '--', what], check=True)
bundle('open')

def load(f): return json.load(open(f)) if os.path.exists(f) else {}
def save(f, v):
    """One line for each tyre."""
    def text(v, n):
        if not isinstance(v, dict): return json.dumps(v)
        return '{\n' + ',\n'.join(' ' * (n + 1) + json.dumps(k) + ': ' + text(x, n + 1) for k, x in v.items()) + '\n' + ' ' * n + '}'
    with open(f, 'w') as o: o.write(text(v, 0) + '\n')
name = lambda f: f.split(os.sep)[-2]
roads = {name(f): load(os.path.join(os.path.dirname(f), 'times.json')) for f in sorted(glob.glob('assets/roads/*/road.json'))}
own = {name(f): load(os.path.join(os.path.dirname(f), 'times.json')) for f in sorted(glob.glob('assets/cars/*/car.json'))}
fresh = {r for r, t in roads.items() if not t}
table = {'%s-%s' % (r, w): dict(t) for r, ways in roads.items() for w, t in ways.items()}
for c, ways in own.items():
    for k, t in ways.items(): table.setdefault(k, {}).setdefault(c, t)

runs = {}
for l in open(sys.argv[1]):
    w = l.split()
    if w and w[0] == 'TIME':
        runs.setdefault(w[1], {}).setdefault(w[2], {})[w[3]] = [float(v) for v in w[4:8]]
for road, cars in runs.items():
    new = set(cars)
    cars = {**table.get(road, {}), **cars}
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
                if v > fit * 1.02 and c in new:
                    print('%-16s %-7s %-12s sector %d: %.1f s, taken as %.1f' % (road, c, t, k + 1, v, fit))
                    v = fit
                out[c][t][k] = v
    r = lambda v: round(v, 1)
    table[road] = {c: {t: [r(sum(v)), r(v[0]), r(v[0] + v[1]), r(sum(v[:3]))] for t, v in l.items()} if c in new else cars[c]
                   for c, l in out.items()}
for key in runs:
    road, way = key.split('-', 1)
    for c, t in table[key].items():
        if c not in runs[key]: continue
        if road in fresh or c in roads[road].get(way, {}) or not own[c] and way not in roads[road]: roads[road].setdefault(way, {})[c] = t
        else: own[c][key] = t
for d, all in (('roads', roads), ('cars', own)):
    for i, t in all.items():
        if t: save('assets/%s/%s/times.json' % (d, i), t)
bundle('pack')
