"""Small helpers for places on a map."""

from math import cos, hypot, radians


def metres(a, b):
    return hypot(a[0] - b[0], (a[1] - b[1]) * cos(radians(a[0]))) * 111_195


def nearest(point, points):
    return min(metres(point, other) for other in points if other is not point)
