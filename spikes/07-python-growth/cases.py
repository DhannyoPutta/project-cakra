"""What each step needs: its inputs, settings and results, and how many rows it gets.

`inputs` is {parameter: (table, share of the rows, file ending)}. A share of 0.1 means
that this table has a tenth of `rows`. All tables of a step grow together.
`sizes` are the rows it was measured with. `trial` is for a step that takes too long and has
no rows: it was measured with these settings, and the time counts this many times.
"""

P, C = "parquet", "csv"


def case(rows, inputs=None, settings=None, gives=None, sizes=(), uses=None, before=None, trial=None):
    return {"rows": rows, "inputs": inputs or {}, "settings": settings or {}, "gives": gives,
            "sizes": list(sizes), "uses": uses, "before": before, "trial": trial}


SALES = {"sales": ("sales", 1, P)}
TRIPS = {"trips": ("trips", 1, P)}
WEATHER = {"weather": ("weather", 1, P)}
PAYMENTS = {"payments": ("payments", 1, P)}
STOPS = {"stops": ("stops", 1, P)}
WISHES = {"wishes": ("wishes", 1, P)}
LINKS = {"links": ("links", 1, P)}
REVIEWS = {"reviews": ("reviews", 1, P)}

K, M = 1_000, 1_000_000

CASES = {
    "holiday_calendar": case(0, settings={"year": 2027}),
    "newest_rows": case(2 * M, SALES, {"lines": 15}, "txt", [125 * K, 500 * K, 2 * M]),
    "file_card": case(2 * M, TRIPS, gives="txt", sizes=[125 * K, 500 * K, 2 * M]),
    "loan_plan": case(0, settings={"amount": 180000.0, "yearly_rate": 0.036, "months": 360}),
    "savings_odds": case(0, settings={"start": 300000.0, "monthly": 1500.0, "months": 360, "tries": 3000000}, gives="value",
                         trial=({"tries": 30000}, 100)),
    "quick_interval": case(0, settings={"average": 503.2, "spread": 8.5, "loaves": 24}, gives="value"),
    "price_by_size": case(0, settings={"size": 50.0}, gives="value"),
    "colour_card": case(0, settings={"shades": 9}, gives="json"),
    "weekday_labels": case(400, {"invoices": ("invoices", 1, C)}, sizes=[400, 40 * K, 200 * K, M]),
    "spend_rules": case(2 * M, PAYMENTS, sizes=[250 * K, 500 * K, M, 2 * M]),
    "dry_spells": case(4 * M, {"weather": ("weather", 1, C)}, sizes=[500 * K, M, 2 * M, 4 * M]),
    "customer_rhythm": case(2 * M, SALES, sizes=[250 * K, 500 * K, M, 2 * M]),
    "shop_summary": case(200 * K, SALES, sizes=[200 * K, 500 * K, M, 2 * M, 4 * M]),
    "busy_hours": case(M, PAYMENTS, gives={"sheet": "csv"}, sizes=[125 * K, 250 * K, 500 * K, M]),
    "tip_label": case(500 * K, TRIPS, sizes=[60 * K, 125 * K, 250 * K, 500 * K]),
    "tidy_reviews": case(900 * K, REVIEWS, sizes=[150 * K, 300 * K, 600 * K, 900 * K]),
    "rain_by_station": case(M, WEATHER, sizes=[M, 2 * M, 4 * M, 8 * M]),
    "top_trips": case(2 * M, TRIPS, sizes=[250 * K, 500 * K, M, 2 * M]),
    "fare_model": case(300 * K, TRIPS, sizes=[300 * K, 600 * K, 1200 * K, 2400 * K]),
    "trip_dots": case(M, TRIPS, gives={"picture": "png"}, sizes=[125 * K, 250 * K, 500 * K, M]),
    "gift_budget": case(3000, WISHES, {"budget": 30000}, "value", [375, 750, 1500, 3000]),
    "spend_by_city": case(300 * K, {"sales": ("sales", 1, P), "customers": ("customers", 0.1, P)},
                          sizes=[300 * K, 600 * K, 1200 * K, 2400 * K, 4800 * K]),
    "night_prices": case(500 * K, {"bookings": ("bookings", 1, P)}, sizes=[60 * K, 125 * K, 250 * K, 500 * K]),
    "smooth_days": case(500 * K, {"hourly": ("sales", 1, C)}, before="smooth_days.sql", sizes=[5 * M, 10 * M, 20 * M]),
    "big_sales": case(6 * M, SALES, sizes=[750 * K, 1500 * K, 3 * M, 6 * M]),
    "pauses": case(M, {"trips": ("trips", 1, C)}, sizes=[125 * K, 250 * K, 500 * K, M]),
    "price_then": case(5 * M, {"sales": ("sales", 1, P), "prices": ("prices", 1, P)}, sizes=[600 * K, 1250 * K, 2500 * K, 5 * M]),
    "nearest_stop": case(200 * K, {"trips": ("trips", 1, P), "stops": ("stops", 0.1, P)}, sizes=[200 * K, 400 * K, 800 * K, 1600 * K, 3200 * K]),
    "weather_at_trip": case(300 * K, {"trips": ("trips", 1, P), "weather": ("weather", 0.05, P)},
                            sizes=[300 * K, 600 * K, 1200 * K, 2400 * K]),
    "fare_tree": case(M, TRIPS, sizes=[125 * K, 250 * K, 500 * K, M]),
    "double_contacts": case(8 * K, {"contacts": ("contacts", 1, C)}, {"alike": 0.92}, sizes=[250, 500, K, 2 * K]),
    "first_purchases": case(1200 * K, {"sales": ("sales", 1, C)}, sizes=[12500, 25 * K, 50 * K, 100 * K]),
    "balance_sheet": case(400 * K, PAYMENTS, {"opening": 1200.0}, sizes=[50 * K, 100 * K, 200 * K, 400 * K]),
    "customer_letters": case(3 * M, SALES, sizes=[50 * K, 100 * K, 200 * K, 400 * K]),
    "record_days": case(1200, WEATHER, sizes=[1200, 5 * K, 10 * K, 20 * K, 40 * K]),
    "stop_distances": case(8 * K, STOPS, sizes=[K, 2 * K, 4 * K, 8 * K]),
    "trip_areas": case(10 * K, {"trips": ("trips", 1, C)}, {"areas": 12}, sizes=[2 * K, 4 * K, 8 * K, 16 * K]),
    "newest_first": case(1500 * K, PAYMENTS, sizes=[40 * K, 80 * K, 160 * K, 300 * K]),
    "neighbours": case(5 * K, {"customers": ("customers", 1, P)}, sizes=[2500, 5 * K, 10 * K, 20 * K]),
    "category_paths": case(600, {"categories": ("categories", 1, P)}, sizes=[600, 2500, 5 * K, 10 * K]),
    "lonely_stops": case(40 * K, STOPS, {"metres": 400}, uses="places.py", sizes=[500, K, 2 * K, 4 * K]),
    "quickest_ways": case(6 * K, {"roads": ("roads", 1, P)}, sizes=[400, 800, 1600, 3200]),
    "best_presents": case(22, WISHES, {"budget": 30000}, sizes=[16, 18, 20, 22]),
    "temperature_curve": case(5 * K, WEATHER, sizes=[K, 2 * K, 4 * K, 8 * K]),
    "round_trips": case(9 * K, STOPS, sizes=[75, 150, 300, 600]),
    "paid_invoices": case(900 * K, {"invoices": ("invoices", 1, P), "payments": ("payments", 1, P)},
                          gives={"sheet": "csv"}, sizes=[K, 2 * K, 4 * K, 8 * K]),
    "page_rank": case(400 * K, LINKS, {"close_enough": 1e-9}, sizes=[400 * K, 800 * K, 1600 * K, 3200 * K]),
    "typical_day": case(400 * K, {"sales": ("sales", 1, P)}, {"package": "statistics", "how": "median"}, "value",
                        [400 * K, 800 * K, 1600 * K, 3200 * K]),
    "word_counts": case(500 * K, REVIEWS, gives={"counts": "csv"}, uses="words.sh",
                        sizes=[60 * K, 125 * K, 250 * K, 500 * K]),
    "bonus_rules": case(300 * K, SALES, {"rule": "max(round(quantity * price * 0.02, 2), 0.1)"},
                        sizes=[40 * K, 80 * K, 150 * K, 300 * K]),
    "demand_curve": case(250 * K, SALES, sizes=[250 * K, 500 * K, M, 2 * M]),
    "fill_minutes": case(300 * K, PAYMENTS, sizes=[40 * K, 80 * K, 150 * K, 300 * K]),
    "linked_groups": case(2 * M, LINKS, sizes=[250 * K, 500 * K, M, 2 * M]),
}
