SELECT zone, count(*) AS trips, avg(fare) AS average_fare
FROM long_trips
JOIN zones USING (zone_id)
GROUP BY zone
ORDER BY average_fare DESC
