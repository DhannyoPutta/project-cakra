//! Makes one query out of a step and the steps it reads, because they run in
//! the database as one.

use std::ops::Range;

use crate::manifest::{Kind, Node};
use crate::project::Project;

/// The text that goes to the database, and whose SQL is where in it.
#[derive(Debug, Default)]
pub(crate) struct Query {
    pub text: String,
    parts: Vec<Part>,
}

#[derive(Debug)]
struct Part {
    step: String,
    range: Range<usize>,
    /// Where this begins in the file of the step.
    start: usize,
}

impl Query {
    /// `node` can have fewer sources than in the project.
    pub fn new(project: &Project, node: &Node) -> Result<Self, String> {
        let mut query = Self::default();
        query.add(project, node)?;
        Ok(query)
    }

    fn add(&mut self, project: &Project, node: &Node) -> Result<(), String> {
        let gone = || format!("`{}` was added after the run started", node.name);
        let code = project.remote_code.get(&node.name).ok_or_else(gone)?;
        // Each step sees only its own inputs, under its own names for them.
        for (index, input) in node.inputs.iter().enumerate() {
            self.text += if index == 0 { "WITH " } else { ", " };
            self.text += &format!("\"{}\" AS (\n", input.name);
            let mut nodes = project.nodes.iter();
            let source = nodes
                .find(|node| node.name == input.node)
                .ok_or_else(gone)?;
            self.add(project, source)?;
            self.text += "\n)";
        }
        let sql = &code.read.sql;
        if !node.inputs.is_empty() {
            self.text += "\nSELECT * FROM (\n";
        }
        let begin = self.text.len();
        self.text += sql;
        self.parts.push(Part {
            step: node.name.clone(),
            range: begin..self.text.len(),
            start: code.text.find(&sql[..]).unwrap_or(0),
        });
        if !node.inputs.is_empty() {
            self.text += "\n) AS result";
        }
        Ok(())
    }

    /// Whose SQL is at this byte of the text, and where in its file.
    pub fn place(&self, offset: usize) -> Option<(&str, usize)> {
        let part = self
            .parts
            .iter()
            .find(|part| part.range.contains(&offset))?;
        Some((&part.step, offset - part.range.start + part.start))
    }
}

/// Every step whose SQL is a part of this one, with itself.
pub(crate) fn parts<'a>(project: &'a Project, node: &'a Node) -> Vec<&'a Node> {
    let mut found = vec![node];
    let mut next = 0;
    while let Some(node) = found.get(next).copied() {
        next += 1;
        for input in &node.inputs {
            let source = project.nodes.iter().find(|node| node.name == input.node);
            let source = source.filter(|node| matches!(node.kind, Kind::Remote(_)));
            if !found.iter().any(|node| node.name == input.node) {
                found.extend(source);
            }
        }
    }
    found
}
