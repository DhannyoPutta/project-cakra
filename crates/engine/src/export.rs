//! Hands a saved result out of the project, as a file that others can read.

use std::path::PathBuf;

use crate::command::Type;
use crate::limits::Limits;
use crate::recipe::Recipes;
use crate::run::{Context, Format, Job, JobInput, Source, recipe_of};
use crate::store::Draft;

/// A result that is ready to be copied. Only valid as long as this exists.
pub struct Exported {
    pub path: PathBuf,
    pub kind: Type,
    _draft: Option<Draft>,
}

/// Finds the result `output` of a step that ran. A table comes in the format
/// `ending`, and everything else as it is.
pub fn export(
    context: &Context<'_>,
    recipes: &Recipes,
    node: &str,
    output: &str,
    ending: &str,
) -> Result<Exported, String> {
    let store_error = |error| format!("could not use the saved results: {error}");
    let saved = context
        .store
        .get(&recipe_of(recipes, node)?.key())
        .map_err(store_error)?;
    let result = saved.and_then(|mut saved| saved.results.remove(output));
    let result = result.ok_or_else(|| format!("`{node}` has no saved result"))?;
    let wanted = Type::File(ending.to_owned());
    if !result.kind.is_table() || result.kind == wanted {
        return Ok(Exported {
            path: result.path,
            kind: result.kind,
            _draft: None,
        });
    }

    let path = std::path::absolute(&result.path).map_err(store_error)?;
    let draft = context.store.draft().map_err(store_error)?;
    let job = Job {
        step: None,
        sql: "FROM result".to_owned(),
        inputs: vec![JobInput {
            name: "result".to_owned(),
            source: match &result.kind {
                Type::File(ending) if ending == "csv" => {
                    Source::Csv(path.to_string_lossy().into_owned())
                }
                Type::File(_) => Source::Parquet(path.to_string_lossy().into_owned()),
                _ => Source::Saved(path),
            },
        }],
        steps: Vec::new(),
        output: draft.result(output, &wanted),
        format: match ending {
            "parquet" => Format::Parquet,
            _ => Format::Csv,
        },
        limits: Limits::default(),
        spill: draft.file("spill"),
        sharing: 1,
    };
    context.engine.run(&job, context.stop).map_err(|failure| {
        format!(
            "could not write `{node}` as `{ending}`: {}",
            failure.message
        )
    })?;
    Ok(Exported {
        path: job.output,
        kind: wanted,
        _draft: Some(draft),
    })
}
