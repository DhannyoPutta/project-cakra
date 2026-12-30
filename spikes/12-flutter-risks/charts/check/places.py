"""Is the point that the chart names the right one? Worked out again from the file alone."""

import csv
import json
import sys

rows = [(name, float(x), float(y)) for name, x, y in list(csv.reader(open(sys.argv[1])))[1:]]
places = json.load(open(sys.argv[2]))["places"]
left, low = min(x for _, x, _ in rows), min(y for _, _, y in rows)
per_x, per_y = (max(x for _, x, _ in rows) - left) / (1384 - 40), (max(y for _, _, y in rows) - low) / (876 - 40)
flat = [(name, 20 + (x - left) / per_x, 856 - (y - low) / per_y, x, y) for name, x, y in rows]
right = named = close = 0
wrong = []
for place in places:
    zoom, (dx, dy) = place["zoom"], place["at"]
    x, y = (place["x"] - dx) / zoom, (place["y"] - dy) / zoom
    name, far, own = min(((one[0], ((one[1] - x) ** 2 + (one[2] - y) ** 2) ** 0.5 * zoom, one) for one in flat), key=lambda one: one[1])
    said = place["said"]
    named += bool(said)
    if far > 14:
        good = not said
    else:
        good = bool(said) and said[0] == name and abs(float(said[1].replace(",", "")) - own[3]) < 0.006 and abs(float(said[2]) - own[4]) < 0.006
    right += good
    if not good:
        wrong.append((name, round(far, 4), said))
print(f"{right} of {len(places)} right. At {named} a point is named, at {len(places) - named} none is near enough.", wrong[:5])
