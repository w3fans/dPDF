//! Keep page links usable before their pages move into another document.
use super::{Graph, page_at, page_inventory, page_reference, patch_object_table};
use anyhow::{Result, ensure};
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

#[derive(Default)]
pub(super) struct Removed {
    pub(super) links: usize,
    pub(super) bookmarks: usize,
}

struct Edits {
    changes: Map<String, Value>,
    removed: Removed,
}

/// Rewrite a private snapshot so its links do not depend on a discarded catalog
/// or page. Returns how many links and opening views had no page left to show.
pub(super) fn normalize(
    path: &Path,
    scratch: &Path,
    document: &mut Value,
    scope: &Scope,
    cancel: Option<&AtomicBool>,
) -> Result<Removed> {
    if edits(document, scope, cancel)?.changes.is_empty() {
        return Ok(Removed::default());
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
    ensure!(
        edits(document, scope, cancel)?.changes.is_empty(),
        "Could not verify navigation repairs before page assembly"
    );
    Ok(removed)
}

pub(super) struct Targets<'a> {
    pages: Vec<&'a str>,
    positions: HashMap<&'a str, usize>,
    scope: &'a Scope,
}

impl Targets<'_> {
    fn outcome<'a>(&self, graph: &mut Graph<'a>, value: &'a Value) -> Result<Outcome> {
        let Self {
            pages,
            positions,
            scope,
        } = self;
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

    // A changed action is copied into its owner. An indirect action can be
    // shared by other annotations, bookmarks or the opening view.
    fn action<'a>(
        &self,
        graph: &mut Graph<'a>,
        source: &'a Value,
        depth: usize,
        lost: &mut bool,
    ) -> Result<Option<Value>> {
        graph.step(depth)?;
        let action = graph.resolve(source)?;
        if action.is_null() {
            return Ok(None);
        }
        if let Some(items) = action.as_array() {
            let mut changed = false;
            let mut kept = Vec::new();
            for item in items {
                match self.action(graph, item, depth + 1, lost)? {
                    None => kept.push(item.clone()),
                    Some(value) => {
                        changed = true;
                        if !value.is_null() {
                            kept.push(value);
                        }
                    }
                }
            }
            return Ok(changed.then(|| match kept.len() {
                0 => Value::Null,
                1 => kept.pop().unwrap(),
                _ => Value::Array(kept),
            }));
        }
        ensure!(action.is_object(), "Unsupported navigation action");
        let next = self.action(graph, &action["/Next"], depth + 1, lost)?;
        let outcome = if action["/S"] == "/GoTo" {
            self.outcome(graph, &action["/D"])?
        } else {
            Outcome::Keep
        };
        match outcome {
            Outcome::Remove => {
                *lost = true;
                let successor = next.unwrap_or_else(|| action["/Next"].clone());
                // An array is valid as /Next but cannot be promoted to /A.
                // Keep a single successor and refuse ambiguous multi-action chains.
                let resolved = if successor == action["/Next"] {
                    graph.resolve(&action["/Next"])?
                } else {
                    &successor
                };
                if let Some(items) = resolved.as_array() {
                    ensure!(
                        items.len() <= 1,
                        "Cannot preserve multiple following actions after page removal"
                    );
                    return Ok(Some(items.first().cloned().unwrap_or_default()));
                }
                Ok(Some(successor))
            }
            Outcome::Keep if next.is_none() => Ok(None),
            _ => {
                let mut updated = action.clone();
                if let Outcome::Direct(destination) = outcome {
                    updated["/D"] = destination;
                }
                if let Some(value) = next {
                    updated["/Next"] = value;
                }
                Ok(Some(without_nulls(updated)))
            }
        }
    }

    pub(super) fn repair<'a>(
        &self,
        graph: &mut Graph<'a>,
        owner: &'a Value,
        updated: &mut Value,
    ) -> Result<bool> {
        let mut lost = false;
        if !owner["/Dest"].is_null() {
            match self.outcome(graph, &owner["/Dest"])? {
                Outcome::Keep => {}
                Outcome::Direct(destination) => updated["/Dest"] = destination,
                Outcome::Remove => {
                    updated["/Dest"] = Value::Null;
                    lost = true;
                }
            }
        }
        if let Some(action) = owner.get("/A")
            && let Some(value) = self.action(graph, action, 0, &mut lost)?
        {
            updated["/A"] = value;
        }
        if let Some(additional) = owner.get("/AA")
            && let Some(value) = self.additional(graph, additional, &mut lost)?
        {
            updated["/AA"] = value;
        }
        Ok(lost)
    }

    fn additional<'a>(
        &self,
        graph: &mut Graph<'a>,
        source: &'a Value,
        lost: &mut bool,
    ) -> Result<Option<Value>> {
        let actions = graph.resolve(source)?;
        let Some(entries) = actions.as_object() else {
            return Ok(None);
        };
        let mut updated = None;
        for (key, action) in entries {
            if let Some(value) = self.action(graph, action, 0, lost)? {
                updated.get_or_insert_with(|| actions.clone())[key] = value;
            }
        }
        Ok(updated.map(without_nulls))
    }

    // Keep an entry's original dictionary (including non-navigation metadata)
    // when converting a zero-based numeric destination to a page reference.
    fn entry<'a>(&self, graph: &mut Graph<'a>, value: &'a Value) -> Result<Option<Value>> {
        let original = graph.resolve(value)?;
        let dest = original.get("/D").unwrap_or(original);
        if !graph.resolve(dest)?.is_array() {
            return Ok(None);
        }
        match self.outcome(graph, dest)? {
            Outcome::Keep => Ok(None),
            Outcome::Remove => Ok(Some(Value::Null)),
            Outcome::Direct(array) if original.is_object() => {
                let mut copy = original.clone();
                copy["/D"] = array;
                Ok(Some(copy))
            }
            Outcome::Direct(array) => Ok(Some(array)),
        }
    }

    fn catalog_names<'a>(
        &self,
        graph: &mut Graph<'a>,
        updated: &mut Value,
        patches: &mut HashMap<*const Value, Value>,
    ) -> Result<()> {
        let catalog = graph.catalog;
        if let Some(legacy) = graph.resolve(&catalog["/Dests"])?.as_object() {
            let mut entries = legacy.clone();
            for (key, value) in legacy {
                if let Some(replacement) = self.entry(graph, value)? {
                    if replacement.is_null() {
                        entries.remove(key);
                    } else {
                        entries.insert(key.clone(), replacement);
                    }
                }
            }
            if &entries != legacy {
                updated["/Dests"] = if entries.is_empty() {
                    Value::Null
                } else {
                    Value::Object(entries)
                };
            }
        }
        let names = graph.resolve(&catalog["/Names"])?;
        if let Some(tree) = names.get("/Dests")
            && let Some(replacement) = self.trim_tree(graph, tree, patches, 0)?
        {
            let mut copy = names.clone();
            copy["/Dests"] = replacement;
            updated["/Names"] = without_nulls(copy);
        }
        Ok(())
    }

    // Only rewrite affected branches. /Kids must retain indirect references,
    // and each remaining child must advertise its real first and last keys.
    fn trim_tree<'a>(
        &self,
        graph: &mut Graph<'a>,
        source: &'a Value,
        patches: &mut HashMap<*const Value, Value>,
        depth: usize,
    ) -> Result<Option<Value>> {
        graph.step(depth)?;
        let tree = graph.resolve(source)?;
        let mut updated = tree.clone();
        let mut limits = Vec::new();
        if let Some(values) = graph.resolve(&tree["/Names"])?.as_array() {
            let (pairs, remainder) = values.as_chunks::<2>();
            ensure!(remainder.is_empty(), "Invalid destination name pairs");
            let mut kept = Vec::new();
            for [key, value] in pairs {
                let entry = self.entry(graph, value)?;
                if entry.as_ref().is_some_and(Value::is_null) {
                    continue;
                }
                kept.push(key.clone());
                kept.push(entry.unwrap_or_else(|| value.clone()));
            }
            if kept == *values {
                return Ok(None);
            }
            if kept.is_empty() {
                return Ok(Some(Value::Null));
            }
            limits.push(kept[0].clone());
            limits.push(kept[kept.len() - 2].clone());
            updated["/Names"] = Value::Array(kept);
        } else if let Some(kids) = graph.resolve(&tree["/Kids"])?.as_array() {
            let mut kept = Vec::new();
            let mut changed = false;
            for child in kids {
                let original = graph.resolve(child)?;
                let replacement = self.trim_tree(graph, child, patches, depth + 1)?;
                changed |= replacement.is_some();
                let node = replacement.as_ref().unwrap_or(original);
                if node.is_null() {
                    continue;
                }
                let bounds = if replacement.is_some() {
                    &node["/Limits"]
                } else {
                    graph.resolve(&original["/Limits"])?
                };
                if kept.is_empty() {
                    limits.push(bounds[0].clone());
                }
                limits.truncate(1);
                limits.push(bounds[1].clone());
                if let Some(value) = replacement {
                    ensure!(child.is_string(), "Invalid direct destination tree child");
                    patches.insert(std::ptr::from_ref(original), value);
                }
                kept.push(child.clone());
            }
            if !changed {
                return Ok(None);
            }
            if kept.is_empty() {
                return Ok(Some(Value::Null));
            }
            updated["/Kids"] = Value::Array(kept);
        } else {
            return Ok(None);
        }
        if depth > 0 {
            ensure!(
                limits.iter().all(Value::is_string),
                "Invalid destination tree limits"
            );
            updated["/Limits"] = Value::Array(limits);
        }
        Ok(Some(updated))
    }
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
    let mut removed = Removed::default();
    let targets = Targets {
        pages,
        positions,
        scope,
    };
    for &index in &scope.selected {
        let page = graph.resolve(&page_at(page_inventory(document)?, index)?["object"])?;
        // A page can run its own open/close actions without any annotations.
        // Patch just this entry so edits to inline annotations survive too.
        let mut lost = false;
        if let Some(source) = page.get("/AA")
            && let Some(updated) = targets.additional(&mut graph, source, &mut lost)?
        {
            replacements.insert(std::ptr::from_ref(source), updated);
            removed.links += usize::from(lost);
        }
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
            let lost = targets.repair(&mut graph, annotation, &mut updated)?;
            if updated != *annotation {
                replacements.insert(key, without_nulls(updated));
                removed.links += usize::from(lost);
            }
        }
    }
    if scope.preserve_catalog {
        super::outlines::prune(
            &mut graph,
            &document["outlines"],
            &targets,
            &mut replacements,
            &mut removed.bookmarks,
        )?;
        let catalog = graph.catalog;
        let mut updated = catalog.clone();
        targets.catalog_names(&mut graph, &mut updated, &mut replacements)?;
        let action = graph.resolve(&catalog["/OpenAction"])?;
        if !action.is_null() {
            let mut lost = false;
            let replacement = if action.is_object() {
                targets.action(&mut graph, &catalog["/OpenAction"], 0, &mut lost)?
            } else {
                match targets.outcome(&mut graph, &catalog["/OpenAction"])? {
                    Outcome::Keep => None,
                    Outcome::Direct(destination) => Some(destination),
                    Outcome::Remove => {
                        lost = true;
                        Some(Value::Null)
                    }
                }
            };
            if let Some(value) = replacement {
                updated["/OpenAction"] = value;
                removed.links += usize::from(lost);
            }
        }
        if updated != *catalog {
            replacements.insert(std::ptr::from_ref(catalog), without_nulls(updated));
        }
    }
    Ok(Edits {
        changes: patch_object_table(document, replacements, cancel)?,
        removed,
    })
}
