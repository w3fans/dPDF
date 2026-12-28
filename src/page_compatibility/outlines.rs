//! Prune local bookmark targets while the original page numbers still resolve.
use super::{Graph, links::Targets};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::HashMap;

type Patches = HashMap<*const Value, Value>;

pub(super) fn prune<'a>(
    graph: &mut Graph<'a>,
    nodes: &'a Value,
    targets: &Targets,
    patches: &mut Patches,
    removed: &mut usize,
) -> Result<()> {
    if nodes.as_array().is_none_or(Vec::is_empty) {
        return Ok(());
    }
    let root = graph.resolve(&graph.catalog["/Outlines"])?;
    let mut updated = root.clone();
    if children(graph, nodes, targets, patches, removed, &mut updated, 0)?.1 {
        patches.insert(std::ptr::from_ref(root), updated);
    }
    Ok(())
}

// Return the number of visible descendants and whether this subtree changed.
// Walk qpdf's bounded outline tree rather than chasing PDF sibling references.
fn children<'a>(
    graph: &mut Graph<'a>,
    nodes: &'a Value,
    targets: &Targets,
    patches: &mut Patches,
    removed: &mut usize,
    parent: &mut Value,
    depth: usize,
) -> Result<(i64, bool)> {
    graph.step(depth)?;
    let mut siblings = Vec::new();
    let mut changed = false;
    let mut visible = 0;
    for node in nodes.as_array().context("Invalid bookmark list")? {
        graph.step(depth)?;
        let reference = &node["object"];
        let original = graph.resolve(reference)?;
        ensure!(original.is_object(), "Missing bookmark dictionary");
        let mut item = original.clone();
        let (count, nested) = if node["kids"].as_array().is_some_and(|kids| !kids.is_empty()) {
            children(
                graph,
                &node["kids"],
                targets,
                patches,
                removed,
                &mut item,
                depth + 1,
            )?
        } else {
            (0, false)
        };
        changed |= nested;
        let lost = targets.repair(graph, original, &mut item)?;
        *removed += usize::from(lost);
        changed |= item != *original;
        // Keep a heading with surviving children and any independent action.
        if (lost || (nested && count == 0))
            && item["/First"].is_null()
            && item["/Dest"].is_null()
            && item["/A"].is_null()
        {
            continue;
        }
        visible += 1;
        if item["/Count"].as_i64().unwrap_or(0) > 0 {
            visible += count;
        }
        siblings.push((reference, original, item));
    }
    if !changed {
        return Ok((visible, false));
    }
    ensure!(parent.is_object(), "Missing bookmark parent");
    parent["/First"] = siblings.first().map_or(Value::Null, |s| s.0.clone());
    parent["/Last"] = siblings.last().map_or(Value::Null, |s| s.0.clone());
    parent["/Count"] = if visible == 0 {
        Value::Null
    } else if depth > 0 && parent["/Count"].as_i64().unwrap_or(0) <= 0 {
        json!(-visible)
    } else {
        json!(visible)
    };
    let mut iter = siblings.into_iter().peekable();
    let mut prev = Value::Null;
    while let Some((reference, original, mut item)) = iter.next() {
        item["/Prev"] = prev;
        item["/Next"] = iter.peek().map_or(Value::Null, |s| s.0.clone());
        prev = reference.clone();
        item.as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null());
        if item != *original {
            patches.insert(std::ptr::from_ref(original), item);
        }
    }
    Ok((visible, true))
}
