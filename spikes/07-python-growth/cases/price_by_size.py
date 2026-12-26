"""Rent for a flat of a given size, from the few offers we wrote down."""

OFFERS = [(28, 410), (35, 480), (41, 560), (55, 690), (62, 745), (80, 930)]


def run(size: float):
    from sklearn.linear_model import LinearRegression

    model = LinearRegression()
    model.fit([[metres] for metres, _ in OFFERS], [rent for _, rent in OFFERS])
    return str(round(float(model.predict([[size]])[0])))
