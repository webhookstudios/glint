#!/usr/bin/env python3
"""Builds crates/glint-core/data/world.bin from Natural Earth's 110m country outlines
(public domain, https://www.naturalearthdata.com). Run once; the result is part of the source.

usage: make-map.py ne_110m_admin_0_countries.geojson crates/glint-core/data/world.bin
File: u16 ring count, then per ring: u16 point count, then i16 pairs (longitude, latitude) in
hundredths of a degree, all little-endian. Only outer rings are kept, and Antarctica is left out.
"""
import json, struct, sys

src, dst = sys.argv[1], sys.argv[2]
rings = []
for f in json.load(open(src))["features"]:
    g = f["geometry"]
    polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    for poly in polys:
        ring = poly[0]
        pts = [(round(x * 100), round(y * 100)) for x, y in ring]
        if pts and pts[0] == pts[-1]:
            pts.pop()
        # drop repeated neighbours made by the rounding
        clean = [p for i, p in enumerate(pts) if i == 0 or p != pts[i - 1]]
        # Antarctica reaches the pole, which a Mercator map cannot show: leave it out.
        if len(clean) >= 3 and min(y for _, y in clean) > -8500:
            rings.append(clean)
out = bytearray(struct.pack("<H", len(rings)))
for r in rings:
    out += struct.pack("<H", len(r))
    for x, y in r:
        out += struct.pack("<hh", x, y)
open(dst, "wb").write(out)
print(len(rings), "rings", sum(len(r) for r in rings), "points", len(out), "bytes")
