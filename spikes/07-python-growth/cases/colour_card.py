"""The colours that the reports use, as hex codes."""

import json


def run(shades: int):
    import matplotlib.pyplot as plt
    from matplotlib.colors import to_hex

    maps = {"sales": "viridis", "rain": "Blues", "change": "RdBu"}
    card = {}
    for use, name in maps.items():
        colours = plt.get_cmap(name)
        card[use] = [to_hex(colours(i / (shades - 1))) for i in range(shades)]
    return json.dumps(card, indent=2)
