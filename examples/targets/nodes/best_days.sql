SELECT shop_id, day, takings
FROM daily_sales
ORDER BY takings DESC, shop_id, day
LIMIT 1 BY shop_id
