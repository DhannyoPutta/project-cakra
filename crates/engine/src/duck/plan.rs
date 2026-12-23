//! Works out how much a query has to do from DuckDB's plan for it. DuckDB makes
//! that plan without running anything.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::complexity::{Amount, Growth, Open, Part};

/// The function behind our stand-ins for the tables of a query. The SQL of a
/// step may not use it, so whoever reads it reads one of them.
pub(crate) const STAND_IN: &str = "repeat_row";

/// More than any computer can go through. Keeps the numbers finite.
const MOST: f64 = 1e30;

/// One table that a query reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Table {
    /// How many rows its stand-in has. Different for each, to tell them apart.
    pub stand_in: u64,
    pub rows: f64,
    pub columns: usize,
    pub bytes: f64,
}

/// One operation, with those that it gets its rows from.
#[derive(Deserialize)]
struct Operation {
    name: String,
    #[serde(default)]
    children: Vec<Operation>,
    #[serde(default)]
    extra_info: Value,
}

impl Operation {
    fn text(&self, name: &str) -> Option<&str> {
        self.extra_info.get(name)?.as_str()
    }

    /// DuckDB also says 0 where it does not know.
    fn estimate(&self) -> Option<f64> {
        let rows: f64 = self.text("Estimated Cardinality")?.parse().ok()?;
        (rows > 0.0).then_some(rows)
    }
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub parts: Vec<Part>,
    pub open: Option<Open>,
    /// An estimate of how many rows come out.
    pub rows: f64,
}

/// What comes out of one operation.
#[derive(Clone, Copy)]
struct Rows {
    count: f64,
    /// How `count` grows with the data. 0 for one row, or for a fixed number.
    power: u32,
}

struct Reader<'a> {
    tables: &'a [Table],
    plan: Plan,
    /// The powers of `n` rows that are sorted somewhere.
    sorted: Vec<u32>,
    /// What each `WITH` gives, by its number.
    with: HashMap<String, Rows>,
}

/// Reads what `EXPLAIN (FORMAT json)` gave.
pub(crate) fn read(json: &str, tables: &[Table]) -> Result<Plan, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    let operations = Vec::<Operation>::deserialize(&mut deserializer)?;
    let mut reader = Reader {
        tables,
        plan: Plan {
            parts: Vec::new(),
            open: None,
            rows: 1.0,
        },
        sorted: Vec::new(),
        with: HashMap::new(),
    };
    for operation in &operations {
        reader.plan.rows = reader.follow(operation).count;
    }
    let Reader {
        mut plan, sorted, ..
    } = reader;
    // Sorting is not another way through the data, but makes the way longer.
    for part in &mut plan.parts {
        part.growth.log = part.growth.power > 0 && sorted.contains(&part.growth.power);
    }
    Ok(plan)
}

impl Reader<'_> {
    fn follow(&mut self, operation: &Operation) -> Rows {
        let name = &operation.name[..];
        // The first part of a `WITH` has to be known before the second.
        let mut children = Vec::new();
        for (position, child) in operation.children.iter().enumerate() {
            let rows = self.follow(child);
            if name == "CTE"
                && position == 0
                && let Some(number) = operation.text("Table Index")
            {
                self.with.insert(number.to_owned(), rows);
            }
            children.push(rows);
        }
        let most = children.iter().map(|rows| rows.count).fold(0.0, f64::max);
        let power = children.iter().map(|rows| rows.power).max().unwrap_or(0);
        let or = |other: f64| operation.estimate().unwrap_or(other).min(MOST);

        match name {
            _ if name.eq_ignore_ascii_case(STAND_IN) => self.table(operation),
            // They take each row on one side with each row on the other. For
            // `<` and `>` DuckDB sorts first, but as many rows can come out.
            "NESTED_LOOP_JOIN"
            | "BLOCKWISE_NL_JOIN"
            | "CROSS_PRODUCT"
            | "PIECEWISE_MERGE_JOIN"
            | "IE_JOIN" => {
                let pairs = children.iter().map(|rows| rows.count).product::<f64>();
                let power = children.iter().map(|rows| rows.power).sum();
                // One row on one side only adds a column to the other. A table
                // with one row today can have more tomorrow.
                let is_one = |rows: &Rows| rows.power == 0 && rows.count <= 1.0;
                if !children.iter().any(is_one) {
                    self.pairs(pairs.min(MOST), power, most);
                }
                let one_side = ["SEMI", "ANTI", "MARK", "SINGLE"];
                let is_filter = operation
                    .text("Join Type")
                    .is_some_and(|kind| one_side.contains(&kind));
                match is_filter {
                    true => Rows {
                        count: or(children[0].count),
                        power: children[0].power,
                    },
                    false => Rows {
                        count: or(pairs),
                        power,
                    },
                }
            }
            "ORDER_BY" | "WINDOW" | "ASOF_JOIN" => {
                self.sorted.push(power);
                Rows {
                    count: or(most),
                    power,
                }
            }
            "UNGROUPED_AGGREGATE" => Rows {
                count: 1.0,
                power: 0,
            },
            "TOP_N" | "LIMIT" | "STREAMING_LIMIT" => {
                let limit = operation.text("Top").or_else(|| operation.text("Limit"));
                match limit.and_then(|limit| limit.parse::<f64>().ok()) {
                    Some(limit) => Rows {
                        count: limit.min(most),
                        power: 0,
                    },
                    None => Rows { count: most, power },
                }
            }
            "UNION" => Rows {
                count: or(children.iter().map(|rows| rows.count).sum()),
                power,
            },
            "EMPTY_RESULT" => Rows {
                count: 0.0,
                power: 0,
            },
            "CTE" => *children.last().unwrap_or(&Rows { count: 1.0, power }),
            "CTE_SCAN" => {
                let known = operation.text("CTE Index").and_then(|n| self.with.get(n));
                known.copied().unwrap_or(Rows {
                    count: or(1.0),
                    power: 1,
                })
            }
            // Nobody knows how many rounds it takes.
            name if name.starts_with("REC") && name.contains("CTE") => {
                self.plan.open = Some(Open::Rounds);
                Rows {
                    count: or(most.max(1.0)),
                    power: 1,
                }
            }
            // Such as `unnest(x)` or `range(t.x)`, once for each row.
            "UNNEST" | "INOUT_FUNCTION" => {
                self.plan.open = self.plan.open.or(Some(Open::Lists));
                Rows {
                    count: or(most),
                    power,
                }
            }
            // Rows that the query makes itself, such as with `range`.
            _ if children.is_empty() => {
                let count = or(1.0);
                if count > 1.0 {
                    self.plan.parts.push(Part {
                        amount: Amount {
                            bytes: count * 8.0,
                            values: count,
                        },
                        growth: Growth::default(),
                        rows: count,
                    });
                }
                Rows { count, power: 0 }
            }
            _ => Rows {
                count: or(most),
                power,
            },
        }
    }

    /// Reading a table counts whole, also when only a part is needed.
    fn table(&mut self, operation: &Operation) -> Rows {
        let estimate = operation.estimate();
        let mut tables = self.tables.iter();
        let found = tables.find(|table| Some(table.stand_in as f64) == estimate);
        // DuckDB sometimes leaves the number out, for example for a sample.
        let largest = || {
            self.tables
                .iter()
                .max_by(|one, other| one.bytes.total_cmp(&other.bytes))
        };
        let Some(table) = found.or_else(largest) else {
            return Rows {
                count: 1.0,
                power: 0,
            };
        };
        self.plan.parts.push(Part {
            amount: Amount {
                bytes: table.bytes.min(MOST),
                values: (table.rows * table.columns as f64).min(MOST),
            },
            growth: Growth {
                power: 1,
                log: false,
            },
            rows: table.rows,
        });
        Rows {
            count: table.rows,
            power: 1,
        }
    }

    /// Each pair is as much to look at as a row of the widest table.
    fn pairs(&mut self, pairs: f64, power: u32, rows: f64) {
        let tables = || self.tables.iter().filter(|table| table.rows > 0.0);
        let bytes = tables().map(|table| table.bytes / table.rows);
        let columns = tables().map(|table| table.columns).max().unwrap_or(1);
        self.plan.parts.push(Part {
            amount: Amount {
                bytes: (pairs * bytes.fold(1.0, f64::max)).min(MOST),
                values: (pairs * columns as f64).min(MOST),
            },
            growth: Growth { power, log: false },
            rows,
        });
    }
}
