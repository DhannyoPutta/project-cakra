"""100,000 made-up visits: a name, how many minutes and how many cups. Always the same ones."""

import random
import sys

chance = random.Random(3)
middles = [(chance.uniform(20, 160), chance.uniform(2, 11), chance.uniform(4, 22), chance.uniform(0.3, 1.4)) for _ in range(9)]
with open(sys.argv[1], "w") as file:
    file.write("name,minutes,cups\n")
    for i in range(int(sys.argv[2])):
        x, y, wide, high = middles[i % 9] if i % 12 else (90, 6, 60, 3)
        file.write(f"visit {i + 1},{chance.gauss(x, wide):.4f},{chance.gauss(y, high):.5f}\n")
