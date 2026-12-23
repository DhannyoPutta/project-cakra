SELECT t.city, s.day, s.takings, s.takings - t.target AS above_target
FROM best_days AS s
JOIN targets AS t USING (shop_id)
ORDER BY t.city
