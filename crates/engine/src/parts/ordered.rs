//! Rows that are steps, one after the other, as they stand in the table.

use super::ranking::without_value;
use super::reading::{Reading, counted};
use crate::approval::visible;
use crate::run::Failure;

pub(super) struct Step {
    pub name: String,
    pub value: f64,
    /// It is a whole and not a change, if the part has a column for that.
    pub is_whole: bool,
}

pub(super) struct Ordered {
    pub steps: Vec<Step>,
    pub left_out: Vec<String>,
}

/// More than `most` steps are refused, because without some of them the others would be wrong.
pub(super) fn ordered(reading: &Reading<'_>, most: usize) -> Result<Ordered, Failure> {
    let whole = match reading.has("whole") {
        true => {
            let column = reading.column("whole")?;
            if column.kind != "BOOLEAN" {
                return Err(Failure::new(format!(
                    "`{}` in `{}` must have `true` for each row that is a whole, and `false` for \
                     the others",
                    visible(&column.name),
                    visible(&reading.table().called)
                )));
            }
            format!("coalesce({}, false)", column.sql())
        }
        false => "false".to_owned(),
    };
    let rows = format!(
        "SELECT row_number() OVER () AS i, {} AS w, {} AS n, {whole} AS h FROM {}",
        reading.column("by")?.words(),
        reading.numbers("of")?,
        reading.from()
    );
    let (all, there): (u64, u64) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER (w IS NOT NULL AND n IS NOT NULL) FROM ({rows})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if there > most as u64 {
        return Err(Failure::new(format!(
            "`{}` has {}, and there is room for {most} steps. Add a step that puts small ones \
             together",
            visible(&reading.table().called),
            counted(there, "row", "rows"),
        )));
    }
    let sql =
        format!("SELECT w, n, h FROM ({rows}) WHERE w IS NOT NULL AND n IS NOT NULL ORDER BY i");
    let steps = reading.all(&sql, |row| {
        Ok(Step {
            name: row.get(0)?,
            value: row.get(1)?,
            is_whole: row.get(2)?,
        })
    })?;
    Ok(Ordered {
        steps,
        left_out: without_value(all - there).into_iter().collect(),
    })
}
