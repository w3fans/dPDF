//! Keep page links usable before their pages move into another document.
use super::{Graph, NULL, page_at, page_inventory, page_reference, patch_object_table};
use anyhow::Result;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::Path,
    sync::atomic::AtomicBool,
};

pub(super) struct Scope {
    /// Pages copied from this document.
    pub(super) selected: BTreeSet<usize>,
    /// Pages that still have a counterpart in the output.
    pub(super) kept: HashSet<usize>,
    /// Whether this document's catalog, and so its destination names, survive.
    pub(super) preserve_catalog: bool,
}

enum Outcome {
    Keep,
    Direct(Value),
    Remove,
}

struct Edits {
    changes: Map<String, Value>,
    removed: usize,
}

/// Rewrite a private snapshot so its links do not depend on a discarded catalog
/// or page. Returns how many links and opening views had no page left to show.
pub(super) fn normalize(
    path: &Path,
    scratch: &Path,
    document: &mut Value,
    scope: &Scope,
    cancel: Option<&AtomicBool>,
) -> Result<usize> {
    if edits(document, scope, cancel)?.changes.is_empty() {
        return Ok(0);
    }
    // qpdf can leave a JSON update unapplied to an object in an object stream.
    // Expanding renumbers objects, so plan the edits again afterwards.
    let rewrite = |changes| {
        crate::assembly::rewrite_metadata(
            path,
            scratch,
            changes,
            "Prepare page links",
            "disable",
            cancel,
        )?;
        crate::assembly::inspect_metadata_cancellable(path, cancel)
    };
    *document = rewrite(Map::new())?;
    let Edits { changes, removed } = edits(document, scope, cancel)?;
    *document = rewrite(changes)?;
    Ok(removed)
}

fn outcome<'a>(
    graph: &mut Graph<'a>,
    pages: &[&str],
    positions: &HashMap<&str, usize>,
    scope: &Scope,
    value: &'a Value,
) -> Result<Outcome> {
    let direct = graph.resolve(value)?.is_array();
    let destination = graph.destination(value, 0, true)?;
    let target = &destination[0];
    // Some writers store a page number where a page reference belongs.
    let index = match target.as_str() {
        Some(reference) => positions.get(reference).copied(),
        None => target
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < pages.len()),
    };
    let Some(index) = index.filter(|index| scope.kept.contains(index)) else {
        return Ok(Outcome::Remove);
    };
    if target.is_string() && (direct || scope.preserve_catalog) {
        return Ok(Outcome::Keep);
    }
    let mut destination = destination.clone();
    destination[0] = json!(pages[index]);
    Ok(Outcome::Direct(destination))
}

/// JSON null removes the entry when qpdf writes the dictionary, but keeping it
/// out of the patch makes the edit easier to compare.
fn without_nulls(mut value: Value) -> Value {
    if let Some(entries) = value.as_object_mut() {
        entries.retain(|_, entry| !entry.is_null());
    }
    value
}

fn edits(document: &Value, scope: &Scope, cancel: Option<&AtomicBool>) -> Result<Edits> {
    let pages = page_inventory(document)?
        .iter()
        .map(page_reference)
        .collect::<Result<Vec<_>>>()?;
    let positions: HashMap<_, _> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| (*page, index))
        .collect();
    let mut graph = Graph::new(document, cancel)?;
    let mut replacements = HashMap::new();
    let mut removed = 0;
    for &index in &scope.selected {
        let page = graph.resolve(&page_at(page_inventory(document)?, index)?["object"])?;
        let Some(annotations) = graph.resolve(&page["/Annots"])?.as_array() else {
            continue;
        };
        for annotation in annotations {
            let annotation = graph.resolve(annotation)?;
            let key = std::ptr::from_ref(annotation);
            if !annotation.is_object() || replacements.contains_key(&key) {
                continue;
            }
            let mut updated = annotation.clone();
            let mut lost = false;
            if !annotation["/Dest"].is_null() {
                match outcome(&mut graph, &pages, &positions, scope, &annotation["/Dest"])? {
                    Outcome::Keep => {}
                    Outcome::Direct(destination) => updated["/Dest"] = destination,
                    Outcome::Remove => {
                        updated["/Dest"] = Value::Null;
                        lost = true;
                    }
                }
            }
            let action = graph.resolve(&annotation["/A"])?;
            if action["/S"] == "/GoTo" {
                match outcome(&mut graph, &pages, &positions, scope, &action["/D"])? {
                    Outcome::Keep => {}
                    Outcome::Direct(destination) => {
                        updated["/A"] = action.clone();
                        updated["/A"]["/D"] = destination;
                    }
                    Outcome::Remove => {
                        // A following action can still work on its own. A list
                        // cannot stand in for one action; validation refuses it.
                        let next = graph.resolve(&action["/Next"])?;
                        if !next.is_array() {
                            updated["/A"] = action["/Next"].clone();
                            lost = true;
                        }
                    }
                }
            }
            if updated != *annotation {
                replacements.insert(key, without_nulls(updated));
                removed += usize::from(lost);
            }
        }
    }
    if scope.preserve_catalog {
        let catalog = graph.catalog;
        let action = graph.resolve(&catalog["/OpenAction"])?;
        let destination = match action["/S"].as_str() {
            Some("/GoTo") if action["/Next"].is_null() => &action["/D"],
            None if !action.is_null() && !action.is_object() => action,
            _ => &NULL,
        };
        if !destination.is_null() {
            let mut updated = catalog.clone();
            match outcome(&mut graph, &pages, &positions, scope, destination)? {
                Outcome::Keep => {}
                Outcome::Direct(destination) => updated["/OpenAction"] = destination,
                Outcome::Remove => {
                    updated["/OpenAction"] = Value::Null;
                    removed += 1;
                }
            }
            if updated != *catalog {
                replacements.insert(std::ptr::from_ref(catalog), without_nulls(updated));
            }
        }
    }
    Ok(Edits {
        changes: patch_object_table(document, replacements, cancel)?,
        removed,
    })
}
