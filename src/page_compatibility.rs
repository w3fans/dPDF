//! Preserve catalog attachments, form calculations, layers and internal navigation.
mod calculations;
mod layers;
mod links;
mod outlines;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet, hash_map::Entry},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use crate::{assembly::inspect_metadata_cancellable, pages::PagePlan};

/// Absent entries and references to missing objects both read as PDF null.
static NULL: Value = Value::Null;

#[derive(Default, PartialEq, Eq)]
pub(crate) struct CatalogAttachments {
    names: HashSet<String>,
    associated: Vec<AssociatedFile>,
}

impl CatalogAttachments {
    fn is_empty(&self) -> bool {
        self.names.is_empty() && self.associated.is_empty()
    }
}

#[derive(PartialEq, Eq)]
struct AssociatedFile {
    attributes: BTreeMap<&'static str, String>,
    embedded_types: BTreeMap<String, Value>,
}

#[derive(Default)]
pub(crate) struct PageMetadata {
    attachments: CatalogAttachments,
    navigation: ReplacementNavigation,
    replacement_labels: Vec<(usize, PageLabel)>,
    calculations: calculations::FormCalculations,
    layers: layers::Layers,
    /// Links and opening views left out because their page is not in the copy.
    pub(crate) removed_links: usize,
    pub(crate) removed_bookmark_targets: usize,
}

struct PageLinks {
    output_page: usize,
    targets: BTreeMap<LinkSlot, LinkTarget>,
}

#[derive(Default)]
struct ReplacementNavigation {
    links: Vec<PageLinks>,
    catalog_targets: BTreeMap<CatalogTarget, NavigationTarget>,
}

impl ReplacementNavigation {
    fn is_empty(&self) -> bool {
        self.links.is_empty() && self.catalog_targets.is_empty()
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum CatalogTarget {
    Opening(usize),
    Legacy(String),
    Named(String),
    BookmarkAction(usize, usize),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum LinkSlot {
    PageAction(String, usize),
    Annotation(usize, usize),
}

struct LinkTarget {
    annotation_identity: [Value; 4],
    destination: NavigationTarget,
}

struct NavigationTarget {
    output_target: usize,
    coordinates: Vec<Value>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PageLabel {
    style: Option<String>,
    prefix: Option<String>,
    start: u64,
}

pub(crate) fn inspect_sources(
    paths: &[PathBuf],
    scratch: &Path,
    plan: &PagePlan,
    preserve_catalog: bool,
    cancel: Option<&AtomicBool>,
) -> Result<PageMetadata> {
    let used_sources: HashSet<_> = plan.pages().iter().map(|page| page.source).collect();
    let mut retained = PageMetadata::default();
    let mut has_labels = false;
    for (index, path) in paths.iter().enumerate() {
        crate::background_jobs::check_cancelled(cancel)?;
        if index != 0 && !used_sources.contains(&index) {
            continue;
        }
        let mut document = inspect_metadata_cancellable(path, cancel)?;
        refuse_xfa(&document)?;
        let primary = index == 0 && preserve_catalog;
        let scope = links::Scope {
            selected: plan
                .pages()
                .iter()
                .filter(|page| page.source == index)
                .map(|page| page.page)
                .collect(),
            // Navigation to a replaced page follows its replacement.
            kept: plan
                .pages()
                .iter()
                .flat_map(|page| {
                    [
                        (page.source == index).then_some(page.page),
                        page.primary_origin.filter(|_| primary),
                    ]
                })
                .flatten()
                .collect(),
            preserve_catalog: primary,
        };
        let removed = links::normalize(path, scratch, &mut document, &scope, cancel)?;
        retained.removed_links += removed.links;
        retained.removed_bookmark_targets += removed.bookmarks;
        if used_sources.contains(&index) || (index == 0 && preserve_catalog) {
            retained.layers.capture(
                &document,
                path,
                plan,
                index,
                index == 0 && preserve_catalog,
                cancel,
            )?;
        }
        retained.calculations.capture(
            &document,
            plan,
            index,
            index == 0 && preserve_catalog,
            cancel,
        )?;
        has_labels |= !catalog(&document)?["/PageLabels"].is_null();
        let attachments = attachment_inventory(&document, cancel)?;
        ensure!(
            attachments.is_empty() || (index == 0 && preserve_catalog),
            "Page assembly cannot preserve catalog attachments or associated files for this edit; originals and existing output preserved"
        );
        if index == 0 && preserve_catalog {
            retained.attachments = attachments;
            retained.capture_primary_navigation(&document, plan, cancel)?;
        }
    }
    if !has_labels {
        retained.replacement_labels.clear();
    }
    Ok(retained)
}

fn catalog_key(document: &Value) -> Result<String> {
    let root = document["qpdf"][1]["trailer"]["value"]["/Root"]
        .as_str()
        .context("Missing PDF catalog reference")?;
    Ok(format!("obj:{root}"))
}

fn catalog(document: &Value) -> Result<&Value> {
    let catalog = &document["qpdf"][1][catalog_key(document)?]["value"];
    ensure!(catalog.is_object(), "Missing PDF catalog dictionary");
    Ok(catalog)
}

pub(crate) fn has_optional_content(document: &Value) -> Result<bool> {
    Ok(!catalog(document)?["/OCProperties"].is_null())
}

pub(crate) fn verify_optional_content(
    source: &Value,
    output: &Value,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    layers::verify_preserved(source, output, cancel)
}

pub(crate) fn attach_layered_marks(
    document: &Value,
    input: &Path,
    scratch: &Path,
    original_pages: usize,
    marked: &[usize],
    cancel: Option<&AtomicBool>,
) -> Result<Map<String, Value>> {
    layers::attach_marks(document, input, scratch, original_pages, marked, cancel)
}

fn refuse_xfa(document: &Value) -> Result<()> {
    let Some(form) = catalog(document)?
        .get("/AcroForm")
        .filter(|form| !form.is_null())
    else {
        return Ok(());
    };
    let form = match form.as_str() {
        Some(reference) => &document["qpdf"][1][format!("obj:{reference}")]["value"],
        None => form,
    };
    ensure!(
        form.is_object() && form["/XFA"].is_null(),
        "Page assembly cannot preserve XFA or unresolved form data; originals and existing output preserved"
    );
    Ok(())
}

fn attachment_inventory(
    document: &Value,
    cancel: Option<&AtomicBool>,
) -> Result<CatalogAttachments> {
    let names = document["attachments"]
        .as_object()
        .context("Missing catalog attachment inventory")?
        .keys()
        .cloned()
        .collect();
    // qpdf's attachment list covers the EmbeddedFiles name tree. Catalog /AF
    // entries can refer to a separate filespec that isn't in that name tree.
    let associated = Graph::new(document, cancel)?
    .catalog_associated_files()
    .context(
        "Page assembly cannot inspect catalog associated files; originals and existing output preserved",
    )?;
    Ok(CatalogAttachments { names, associated })
}

fn is_reference(text: &str) -> bool {
    let mut parts = text.split_whitespace();
    parts.next().is_some_and(|part| part.parse::<u32>().is_ok())
        && parts.next().is_some_and(|part| part.parse::<u16>().is_ok())
        && parts.next() == Some("R")
        && parts.next().is_none()
}

struct Graph<'a> {
    objects: &'a Value,
    catalog: &'a Value,
    names: Option<HashMap<&'a str, &'a Value>>,
    remaining: usize,
    cancel: Option<&'a AtomicBool>,
}
impl<'a> Graph<'a> {
    fn new(document: &'a Value, cancel: Option<&'a AtomicBool>) -> Result<Self> {
        Ok(Self {
            objects: &document["qpdf"][1],
            catalog: catalog(document)?,
            names: None,
            remaining: 1_000_000,
            cancel,
        })
    }

    fn step(&mut self, depth: usize) -> Result<()> {
        crate::background_jobs::check_cancelled(self.cancel)?;
        ensure!(
            depth < 64 && self.remaining > 0,
            "Page-link metadata exceeds its bounded validation scope"
        );
        self.remaining -= 1;
        Ok(())
    }
    fn resolve(&mut self, mut value: &'a Value) -> Result<&'a Value> {
        for _ in 0..16 {
            self.step(0)?;
            let Some(reference) = value.as_str().filter(|text| is_reference(text)) else {
                return Ok(value);
            };
            let Some(record) = self.objects.get(format!("obj:{reference}")) else {
                return Ok(&NULL);
            };
            value = record
                .get("value")
                .context("Unresolved page-link metadata reference")?;
        }
        bail!("Page-link reference exceeds 16 levels")
    }

    fn page_label(&mut self, page: &'a Value, index: usize) -> Result<PageLabel> {
        let label = self.resolve(&page["label"])?;
        if label.is_null() {
            return Ok(PageLabel {
                style: Some("/D".into()),
                prefix: None,
                start: index as u64 + 1,
            });
        }
        ensure!(label.is_object(), "Invalid page-label dictionary");
        let start = self.resolve(&label["/St"])?;
        let start = if start.is_null() {
            1
        } else {
            start
                .as_u64()
                .filter(|number| *number > 0)
                .context("Invalid page-label start")?
        };
        let mut label_string = |key: &str| -> Result<Option<String>> {
            let value = self.resolve(&label[key])?;
            if value.is_null() {
                return Ok(None);
            }
            Ok(Some(
                value
                    .as_str()
                    .context("Invalid page-label string")?
                    .to_owned(),
            ))
        };
        let style = label_string("/S")?;
        let prefix = label_string("/P")?;
        ensure!(
            style
                .as_deref()
                .is_none_or(|style| matches!(style, "/D" | "/R" | "/r" | "/A" | "/a")),
            "Unsupported page-label style"
        );
        ensure!(
            prefix
                .as_deref()
                .is_none_or(|text| text.starts_with("u:") || text.starts_with("b:")),
            "Invalid page-label prefix"
        );
        Ok(PageLabel {
            style,
            prefix,
            start,
        })
    }

    fn catalog_associated_files(&mut self) -> Result<Vec<AssociatedFile>> {
        let associated = self.resolve(&self.catalog["/AF"])?;
        if associated.is_null() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        for value in associated.as_array().context("Invalid catalog /AF array")? {
            let spec = self.resolve(value)?;
            ensure!(spec.is_object(), "Invalid associated file specification");
            let mut attributes = BTreeMap::new();
            for key in [
                "/F",
                "/UF",
                "/DOS",
                "/Mac",
                "/Unix",
                "/FS",
                "/Desc",
                "/AFRelationship",
            ] {
                if let Some(attribute) = spec.get(key)
                    && let Some(attribute) = self.resolve(attribute)?.as_str()
                {
                    attributes.insert(key, attribute.to_owned());
                }
            }
            let mut embedded_types = BTreeMap::new();
            let embedded = self.resolve(&spec["/EF"])?;
            if !embedded.is_null() {
                for (key, stream) in embedded
                    .as_object()
                    .context("Invalid embedded file table")?
                {
                    self.step(0)?;
                    let reference = stream.as_str().context("Missing embedded file reference")?;
                    let dictionary = self.objects[format!("obj:{reference}")]["stream"]["dict"]
                        .as_object()
                        .context("Missing embedded file stream")?;
                    embedded_types.insert(
                        key.clone(),
                        dictionary.get("/Subtype").cloned().unwrap_or_default(),
                    );
                }
            }
            files.push(AssociatedFile {
                attributes,
                embedded_types,
            });
        }
        Ok(files)
    }
    fn index_names(
        &mut self,
        tree: &'a Value,
        names: &mut HashMap<&'a str, &'a Value>,
        depth: usize,
    ) -> Result<()> {
        self.step(depth)?;
        let tree = self.resolve(tree)?;
        if let Some(values) = self.resolve(&tree["/Names"])?.as_array() {
            let (pairs, remainder) = values.as_chunks::<2>();
            ensure!(remainder.is_empty(), "Invalid destination name pairs");
            for pair in pairs {
                self.step(depth)?;
                if let Some(name) = self.resolve(&pair[0])?.as_str() {
                    names.entry(name).or_insert(&pair[1]);
                }
            }
        }
        if let Some(kids) = self.resolve(&tree["/Kids"])?.as_array() {
            for child in kids {
                self.index_names(child, names, depth + 1)?;
            }
        }
        Ok(())
    }
    /// Look a name up once per document: long reports can hold thousands of
    /// links into an equally long name tree.
    fn load_names(&mut self) -> Result<()> {
        if self.names.is_none() {
            let mut names = HashMap::new();
            let catalog = self.resolve(&self.catalog["/Names"])?;
            self.index_names(&catalog["/Dests"], &mut names, 0)?;
            self.names = Some(names);
        }
        Ok(())
    }
    fn named(&mut self, name: &str) -> Result<Option<&'a Value>> {
        self.load_names()?;
        Ok(self
            .names
            .as_ref()
            .and_then(|names| names.get(name).copied()))
    }
    /// Follow a destination to its explicit array. A name that this document
    /// does not define was already broken in the source and reads as null.
    fn destination(
        &mut self,
        value: &'a Value,
        depth: usize,
        primary_catalog: bool,
    ) -> Result<&'a Value> {
        self.step(depth)?;
        let value = self.resolve(value)?;
        if value.is_array() {
            return Ok(value);
        }
        if let Some(destination) = value.get("/D") {
            return self.destination(destination, depth + 1, primary_catalog);
        }
        let Some(name) = value.as_str() else {
            return Ok(&NULL);
        };
        // A secondary link may match a name in the output catalog while pointing
        // to a different page than it did in its own document.
        if !primary_catalog {
            return Ok(&NULL);
        }
        // A string selects the name tree. A PDF name selects legacy /Dests.
        // Producers sometimes use the other representation, so only fall back
        // when there is no entry in the correct namespace.
        let legacy = self.resolve(&self.catalog["/Dests"])?;
        let target = if let Some(text) = name.strip_prefix('/') {
            match legacy.get(name) {
                Some(target) => Some(target),
                None => self.named(&format!("u:{text}"))?,
            }
        } else {
            self.named(name)?.or_else(|| {
                name.strip_prefix("u:")
                    .and_then(|text| legacy.get(format!("/{text}")))
            })
        };
        match target {
            Some(target) => self.destination(target, depth + 1, primary_catalog),
            None => Ok(&NULL),
        }
    }
    fn action(
        &mut self,
        value: &'a Value,
        depth: usize,
        primary_catalog: bool,
        visit: &mut impl FnMut(&'a Value) -> Result<()>,
    ) -> Result<()> {
        self.step(depth)?;
        let value = self.resolve(value)?;
        if let Some(actions) = value.as_array() {
            for action in actions {
                self.action(action, depth + 1, primary_catalog, visit)?;
            }
            return Ok(());
        }
        if value.is_null() {
            return Ok(());
        }
        let action = value.as_object().context("Unsupported page-link action")?;
        if action.get("/S").and_then(Value::as_str) == Some("/GoTo") {
            visit(self.destination(
                action.get("/D").unwrap_or(&NULL),
                depth + 1,
                primary_catalog,
            )?)?;
        }
        if let Some(next) = action.get("/Next") {
            self.action(next, depth + 1, primary_catalog, visit)?;
        }
        Ok(())
    }
    fn visit_opening_views(
        &mut self,
        mut visit: impl FnMut(usize, &'a Value) -> Result<()>,
    ) -> Result<()> {
        let action = self.resolve(&self.catalog["/OpenAction"])?;
        if action.is_null() {
            return Ok(());
        }
        if action.is_array() {
            return visit(0, self.destination(action, 0, true)?);
        }
        let mut ordinal = 0;
        self.action(action, 0, true, &mut |destination| {
            visit(ordinal, destination)?;
            ordinal += 1;
            Ok(())
        })
    }
    // A named destination may be used by another document even if the
    // current PDF has no annotation referring to it. Track it independently.
    fn visit_catalog_targets(
        &mut self,
        document: &'a Value,
        mut visit: impl FnMut(CatalogTarget, &'a Value) -> Result<()>,
    ) -> Result<()> {
        self.visit_opening_views(|index, value| visit(CatalogTarget::Opening(index), value))?;
        if let Some(entries) = self.resolve(&self.catalog["/Dests"])?.as_object() {
            for (key, value) in entries {
                visit(
                    CatalogTarget::Legacy(key.clone()),
                    self.destination(value, 0, true)?,
                )?;
            }
        }
        self.load_names()?;
        let entries: Vec<_> = self
            .names
            .iter()
            .flat_map(|names| names.iter())
            .map(|(&key, &value)| (key, value))
            .collect();
        for (key, value) in entries {
            visit(
                CatalogTarget::Named(key.to_owned()),
                self.destination(value, 0, true)?,
            )?;
        }
        // page_bookmarks handles each primary /Dest and /A. Actions after
        // that first one can independently refer to a replaced page.
        let mut stack: Vec<_> = document["outlines"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .collect();
        let mut index = 0;
        while let Some(node) = stack.pop() {
            let item = self.resolve(&node["object"])?;
            let action = self.resolve(&item["/A"])?;
            if let Some(next) = action.get("/Next") {
                let mut ordinal = 0;
                self.action(next, 0, true, &mut |destination| {
                    visit(CatalogTarget::BookmarkAction(index, ordinal), destination)?;
                    ordinal += 1;
                    Ok(())
                })?;
            }
            index += 1;
            if let Some(kids) = node["kids"].as_array() {
                stack.extend(kids.iter().rev());
            }
        }
        Ok(())
    }

    fn visit_page_links(
        &mut self,
        page: &'a Value,
        primary_catalog: bool,
        mut visit: impl FnMut(LinkSlot, &'a Value, &'a Value) -> Result<()>,
    ) -> Result<()> {
        self.step(0)?;
        let dictionary = self.resolve(page.get("object").context("Missing page reference")?)?;
        if let Some(actions) = self.resolve(&dictionary["/AA"])?.as_object() {
            for (trigger, action) in actions {
                let mut ordinal = 0;
                self.action(action, 0, primary_catalog, &mut |destination| {
                    let slot = LinkSlot::PageAction(trigger.clone(), ordinal);
                    ordinal += 1;
                    visit(slot, &NULL, destination)
                })?;
            }
        }
        let Some(annotations) = dictionary.get("/Annots") else {
            return Ok(());
        };
        let annotations = self.resolve(annotations)?;
        if annotations.is_null() {
            return Ok(());
        }
        for (index, annotation) in annotations
            .as_array()
            .context("Invalid page annotations")?
            .iter()
            .enumerate()
        {
            self.step(0)?;
            let annotation = self.resolve(annotation)?;
            if annotation.is_null() {
                continue;
            }
            ensure!(annotation.is_object(), "Invalid page annotation dictionary");
            let mut ordinal = 0;
            let mut visit_destination = |destination| {
                let location = LinkSlot::Annotation(index, ordinal);
                ordinal += 1;
                visit(location, annotation, destination)
            };
            if let Some(destination) = annotation.get("/Dest") {
                visit_destination(self.destination(destination, 0, primary_catalog)?)?;
            }
            if let Some(action) = annotation.get("/A") {
                self.action(action, 0, primary_catalog, &mut visit_destination)?;
            }
            if let Some(additional) = annotation.get("/AA") {
                let additional = self
                    .resolve(additional)?
                    .as_object()
                    .context("Invalid annotation actions")?;
                for action in additional.values() {
                    self.action(action, 0, primary_catalog, &mut visit_destination)?;
                }
            }
        }
        Ok(())
    }
}

fn page_inventory(document: &Value) -> Result<&[Value]> {
    document["pages"]
        .as_array()
        .map(Vec::as_slice)
        .context("Missing page inventory")
}

fn page_reference(page: &Value) -> Result<&str> {
    page["object"]
        .as_str()
        .context("Invalid PDF page reference")
}

fn page_at(pages: &[Value], index: usize) -> Result<&Value> {
    pages
        .get(index)
        .context("Page-link inventory does not match the page plan")
}

fn link_identity<'a>(graph: &mut Graph<'a>, annotation: &'a Value) -> Result<[Value; 4]> {
    let mut identity = [Value::Null, Value::Null, Value::Null, Value::Null];
    // Use annotation data that survives qpdf's object renumbering to check
    // the slot before changing it. Rect entries can themselves be indirect.
    for (entry, key) in identity
        .iter_mut()
        .zip(["/Subtype", "/Rect", "/NM", "/Contents"])
    {
        let value = graph.resolve(&annotation[key])?;
        *entry = match value.as_array() {
            Some(values) => Value::Array(
                values
                    .iter()
                    .map(|value| graph.resolve(value).cloned())
                    .collect::<Result<_>>()?,
            ),
            None => value.clone(),
        };
    }
    Ok(identity)
}

fn link_coordinates<'a>(graph: &mut Graph<'a>, destination: &'a Value) -> Result<Vec<Value>> {
    let values = destination
        .as_array()
        .context("Invalid page-link destination")?;
    ensure!(
        (2..=6).contains(&values.len()),
        "Unsupported page-link destination"
    );
    values[1..]
        .iter()
        .map(|value| {
            let value = graph.resolve(value)?;
            ensure!(
                value.is_number()
                    || value.is_null()
                    || value.as_str().is_some_and(|text| text.starts_with('/')),
                "Unsupported page-link coordinate"
            );
            Ok(value.clone())
        })
        .collect()
}

fn capture_navigation(
    document: &Value,
    plan: &PagePlan,
    cancel: Option<&AtomicBool>,
) -> Result<ReplacementNavigation> {
    let pages = page_inventory(document)?;
    let retained: HashSet<_> = plan
        .pages()
        .iter()
        .filter(|page| page.source == 0)
        .map(|page| page.page)
        .collect();
    let mut replaced = HashMap::new();
    for (index, page) in plan.pages().iter().enumerate() {
        if let Some(origin) = page.primary_origin
            && !retained.contains(&origin)
        {
            replaced
                .entry(page_reference(page_at(pages, origin)?)?)
                .or_insert(index);
        }
    }
    if replaced.is_empty() {
        return Ok(ReplacementNavigation::default());
    }
    let mut graph = Graph::new(document, cancel)?;
    let mut identity = Graph::new(document, cancel)?;
    let mut navigation = ReplacementNavigation::default();
    graph.visit_catalog_targets(document, |ordinal, destination| {
        if let Some(&output_target) = destination[0]
            .as_str()
            .and_then(|reference| replaced.get(reference))
        {
            navigation.catalog_targets.insert(
                ordinal,
                NavigationTarget {
                    output_target,
                    coordinates: link_coordinates(&mut identity, destination)?,
                },
            );
        }
        Ok(())
    })?;
    for (output_page, page) in plan
        .pages()
        .iter()
        .enumerate()
        .filter(|(_, page)| page.source == 0)
    {
        let mut targets = BTreeMap::new();
        graph.visit_page_links(
            page_at(pages, page.page)?,
            true,
            |slot, annotation, destination| {
                if let Some(&output_target) = destination[0]
                    .as_str()
                    .and_then(|reference| replaced.get(reference))
                {
                    targets.insert(
                        slot,
                        LinkTarget {
                            annotation_identity: link_identity(&mut identity, annotation)?,
                            destination: NavigationTarget {
                                output_target,
                                coordinates: link_coordinates(&mut identity, destination)?,
                            },
                        },
                    );
                }
                Ok(())
            },
        )?;
        if !targets.is_empty() {
            navigation.links.push(PageLinks {
                output_page,
                targets,
            });
        }
    }
    Ok(navigation)
}

impl PageMetadata {
    fn capture_primary_navigation(
        &mut self,
        document: &Value,
        plan: &PagePlan,
        cancel: Option<&AtomicBool>,
    ) -> Result<()> {
        self.navigation = capture_navigation(document, plan, cancel)?;
        let pages = page_inventory(document)?;
        let mut graph = Graph::new(document, cancel)?;
        for (output, page) in plan.pages().iter().enumerate() {
            if let Some(origin) = page.primary_origin
                && (page.source != 0 || origin != page.page)
            {
                let label = graph.page_label(page_at(pages, origin)?, output)?;
                self.replacement_labels.push((output, label));
            }
        }
        Ok(())
    }

    pub(crate) fn capture_overlay_navigation(
        document: &Value,
        plan: &PagePlan,
        cancel: Option<&AtomicBool>,
    ) -> Result<Self> {
        let mut metadata = Self::default();
        metadata.capture_primary_navigation(document, plan, cancel)?;
        if catalog(document)?["/PageLabels"].is_null() {
            metadata.replacement_labels.clear();
        }
        Ok(metadata)
    }

    pub(crate) fn needs_metadata_restore(&self) -> bool {
        !self.navigation.is_empty()
            || !self.replacement_labels.is_empty()
            || self.calculations.is_present()
            || self.layers.is_present()
    }

    fn visit_replacement_destinations<'a>(
        &self,
        document: &'a Value,
        cancel: Option<&'a AtomicBool>,
        mut visit: impl FnMut(&'a Value, &'a str) -> Result<()>,
    ) -> Result<()> {
        if self.navigation.is_empty() {
            return Ok(());
        }
        let pages = page_inventory(document)?;
        let mut graph = Graph::new(document, cancel)?;
        let mut identity = Graph::new(document, cancel)?;
        let mut seen = 0;
        if !self.navigation.catalog_targets.is_empty() {
            graph.visit_catalog_targets(document, |ordinal, destination| {
                if let Some(target) = self.navigation.catalog_targets.get(&ordinal) {
                    ensure!(
                        target.coordinates == link_coordinates(&mut identity, destination)?,
                        "Catalog destination changed during page assembly"
                    );
                    visit(
                        destination,
                        page_reference(page_at(pages, target.output_target)?)?,
                    )?;
                    seen += 1;
                }
                Ok(())
            })?;
            ensure!(
                seen == self.navigation.catalog_targets.len(),
                "Catalog destination disappeared during page assembly"
            );
        }
        for page in &self.navigation.links {
            let mut seen = 0;
            graph.visit_page_links(
                page_at(pages, page.output_page)?,
                true,
                |slot, annotation, destination| {
                    if let Some(target) = page.targets.get(&slot) {
                        ensure!(
                            target.annotation_identity == link_identity(&mut identity, annotation)?
                                && target.destination.coordinates
                                    == link_coordinates(&mut identity, destination)?,
                            "Internal page-link identity changed during assembly"
                        );
                        visit(
                            destination,
                            page_reference(page_at(pages, target.destination.output_target)?)?,
                        )?;
                        seen += 1;
                    }
                    Ok(())
                },
            )?;
            ensure!(
                seen == page.targets.len(),
                "Internal page link disappeared during assembly"
            );
        }
        Ok(())
    }

    fn navigation_edits(
        &self,
        document: &Value,
        cancel: Option<&AtomicBool>,
    ) -> Result<Map<String, Value>> {
        if self.navigation.is_empty() {
            return Ok(Map::new());
        }
        let pages = page_inventory(document)?
            .iter()
            .map(page_reference)
            .collect::<Result<HashSet<_>>>()?;
        let mut repairs = HashMap::new();
        self.visit_replacement_destinations(document, cancel, |destination, expected| {
            let current = destination[0]
                .as_str()
                .context("Missing internal navigation target")?;
            if current != expected {
                ensure!(
                    !pages.contains(current),
                    "Internal navigation points to a different retained page"
                );
                let mut repaired = destination.clone();
                repaired[0] = json!(expected);
                match repairs.entry(std::ptr::from_ref(destination)) {
                    Entry::Vacant(entry) => {
                        entry.insert(repaired);
                    }
                    Entry::Occupied(entry) => ensure!(
                        *entry.get() == repaired,
                        "Shared navigation has conflicting replacements"
                    ),
                }
            }
            Ok(())
        })?;
        patch_object_table(document, repairs, cancel)
    }

    pub(crate) fn restore(
        &mut self,
        input: &Path,
        scratch: &Path,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Vec<PageLabel>>> {
        if !self.needs_metadata_restore() {
            return Ok(None);
        }
        let document = inspect_metadata_cancellable(input, cancel)?;
        let mut changes = self.navigation_edits(&document, cancel)?;
        let expected_labels = self.restore_page_labels(&document, &mut changes, cancel)?;
        self.calculations.restore(&document, &mut changes, cancel)?;
        self.layers.restore(&document, &mut changes, cancel)?;
        if !changes.is_empty() {
            crate::assembly::rewrite_metadata(
                input,
                scratch,
                changes,
                "Restore assembled PDF metadata",
                "preserve",
                cancel,
            )?;
        }
        Ok(expected_labels)
    }

    fn restore_page_labels(
        &self,
        document: &Value,
        changes: &mut Map<String, Value>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<Vec<PageLabel>>> {
        if self.replacement_labels.is_empty() {
            return Ok(None);
        }
        let mut labels = page_labels(document, cancel)?;
        let mut changed = false;
        for (index, label) in &self.replacement_labels {
            let current = labels
                .get_mut(*index)
                .context("Missing replacement page label")?;
            if current != label {
                current.clone_from(label);
                changed = true;
            }
        }
        if changed {
            // A named destination can already have changed the catalog in this
            // patch. Retain that edit and the rest of the catalog dictionary.
            let key = catalog_key(document)?;
            let current = catalog(document)?;
            let record = changes
                .entry(key)
                .or_insert_with(|| json!({"value": current}));
            record["value"]["/PageLabels"] = page_label_tree(&labels);
        }
        Ok(Some(labels))
    }

    pub(crate) fn validate(
        &self,
        document: &Value,
        plan: &PagePlan,
        preserve_catalog: bool,
        expected_labels: Option<&[PageLabel]>,
        cancel: Option<&AtomicBool>,
    ) -> Result<()> {
        validate(document, &self.attachments, plan, preserve_catalog, cancel)?;
        self.calculations.validate(document, cancel)?;
        self.layers.validate(document, cancel)?;
        self.validate_navigation(document, expected_labels, cancel)
    }

    pub(crate) fn validate_navigation(
        &self,
        document: &Value,
        expected_labels: Option<&[PageLabel]>,
        cancel: Option<&AtomicBool>,
    ) -> Result<()> {
        if let Some(expected) = expected_labels {
            ensure!(
                page_labels(document, cancel)? == expected,
                "Page-label replacement validation failed"
            );
        }
        self.visit_replacement_destinations(document, cancel, |destination, expected| {
            ensure!(
                destination[0].as_str() == Some(expected),
                "Page navigation replacement validation failed"
            );
            Ok(())
        })
    }
}

fn page_labels(document: &Value, cancel: Option<&AtomicBool>) -> Result<Vec<PageLabel>> {
    let mut graph = Graph::new(document, cancel)?;
    page_inventory(document)?
        .iter()
        .enumerate()
        .map(|(index, page)| graph.page_label(page, index))
        .collect()
}

fn page_label_tree(labels: &[PageLabel]) -> Value {
    let mut numbers = Vec::new();
    let mut previous: Option<&PageLabel> = None;
    for (index, label) in labels.iter().enumerate() {
        if !previous.is_some_and(|prior| {
            prior.style == label.style
                && prior.prefix == label.prefix
                && prior.start.checked_add(1) == Some(label.start)
        }) {
            let mut entry = json!({"/St":label.start});
            if let Some(style) = &label.style {
                entry["/S"] = json!(style);
            }
            if let Some(prefix) = &label.prefix {
                entry["/P"] = json!(prefix);
            }
            numbers.extend([json!(index), entry]);
        }
        previous = Some(label);
    }
    json!({"/Nums":numbers})
}

/// Replace borrowed JSON values wherever they sit in the PDF object table.
/// A value can be shared by several links or nested in an indirect action or
/// the catalog name tree, so identify the value itself and change only that.
fn patch_object_table(
    document: &Value,
    mut replacements: HashMap<*const Value, Value>,
    cancel: Option<&AtomicBool>,
) -> Result<Map<String, Value>> {
    let mut changes = Map::new();
    let table = document["qpdf"][1]
        .as_object()
        .context("Missing PDF object table")?;
    for (key, record) in table {
        if replacements.is_empty() {
            break;
        }
        crate::background_jobs::check_cancelled(cancel)?;
        if let Some(patch) = record
            .get("value")
            .and_then(|value| patch_values(value, &mut replacements))
        {
            changes.insert(key.clone(), json!({"value": patch}));
        }
    }
    ensure!(
        replacements.is_empty(),
        "Could not locate assembled navigation destination"
    );
    Ok(changes)
}

fn patch_values(value: &Value, replacements: &mut HashMap<*const Value, Value>) -> Option<Value> {
    if let Some(replacement) = replacements.remove(&std::ptr::from_ref(value)) {
        return Some(replacement);
    }
    let mut patched = None;
    match value {
        Value::Array(values) => {
            for (index, child) in values.iter().enumerate() {
                if let Some(new) = patch_values(child, replacements) {
                    patched.get_or_insert_with(|| value.clone())[index] = new;
                }
            }
        }
        Value::Object(values) => {
            for (key, child) in values {
                if let Some(new) = patch_values(child, replacements) {
                    patched.get_or_insert_with(|| value.clone())[key] = new;
                }
            }
        }
        _ => {}
    }
    patched
}

fn validate(
    document: &Value,
    attachments: &CatalogAttachments,
    plan: &PagePlan,
    preserve_catalog: bool,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    crate::background_jobs::check_cancelled(cancel)?;
    ensure!(
        &attachment_inventory(document, cancel)? == attachments,
        "Page assembly changed the catalog attachment inventory; originals and existing output preserved"
    );
    let output_pages = page_inventory(document)?;
    ensure!(
        output_pages.len() == plan.pages().len(),
        "Output has an unexpected page count"
    );
    let pages = output_pages
        .iter()
        .map(page_reference)
        .collect::<Result<HashSet<_>>>()?;
    let mut graph = Graph::new(document, cancel)?;
    if preserve_catalog {
        graph.visit_opening_views(|_, destination| {
            ensure!(
                destination[0].as_str().is_some_and(|page| pages.contains(page)),
                "PDF opening view targets a page outside the output page tree"
            );
            Ok(())
        })
        .context("Page assembly cannot preserve the PDF opening view; originals and existing output preserved")?;
    }
    for (page, source) in output_pages.iter().zip(plan.pages()) {
        graph.visit_page_links(page, preserve_catalog && source.source == 0, |_, _, destination| {
            ensure!(destination[0].as_str().is_some_and(|page| pages.contains(page)), "Retained page link targets a page outside the output page tree");
            Ok(())
        }).context("Page assembly cannot preserve retained internal page links; originals and existing output preserved")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn validate(
        document: &Value,
        attachments: &CatalogAttachments,
        cancel: Option<&AtomicBool>,
    ) -> Result<()> {
        super::validate(
            document,
            attachments,
            &PagePlan::new(vec![1]).unwrap(),
            true,
            cancel,
        )
    }

    fn document(destination: Value) -> Value {
        json!({
            "attachments": {}, "pages": [{"object": "3 0 R"}],
            "qpdf": [{}, {
                "trailer": {"value": {"/Root": "1 0 R"}},
                "obj:1 0 R": {"value": {"/Type": "/Catalog"}},
                "obj:3 0 R": {"value": {"/Annots": ["5 0 R"]}},
                "obj:5 0 R": {"value": {"/Type": "/Annot", "/Subtype": "/Link", "/Dest": destination}}
            }]
        })
    }
    #[test]
    fn direct_destinations_must_refer_to_an_output_page() {
        assert!(
            validate(
                &document(json!(["3 0 R", "/Fit"])),
                &CatalogAttachments::default(),
                None
            )
            .is_ok()
        );
        for target in [
            json!(["4 0 R", "/Fit"]),
            json!([0, "/Fit"]),
            json!([]),
            Value::Null,
        ] {
            assert!(validate(&document(target), &CatalogAttachments::default(), None).is_err());
        }
    }
    #[test]
    fn named_tree_and_legacy_destination_dictionaries_are_resolved() {
        let mut tree = document(json!("u:generated target R"));
        tree["qpdf"][1]["obj:1 0 R"]["value"]["/Names"] = json!({"/Dests": {"/Kids": ["7 0 R"]}});
        tree["qpdf"][1]["obj:7 0 R"] =
            json!({"value": {"/Names": ["u:generated target R", {"/D": ["3 0 R", "/Fit"]}]}});
        assert!(validate(&tree, &CatalogAttachments::default(), None).is_ok());
        tree["qpdf"][1]["obj:7 0 R"]["value"]["/Names"][1]["/D"][0] = json!("4 0 R");
        assert!(validate(&tree, &CatalogAttachments::default(), None).is_err());
        let mut legacy = document(json!("/target"));
        legacy["qpdf"][1]["obj:1 0 R"]["value"]["/Dests"] =
            json!({"/target": {"/D": ["3 0 R", "/Fit"]}});
        assert!(validate(&legacy, &CatalogAttachments::default(), None).is_ok());
        assert!(
            validate(
                &document(json!("u:missing")),
                &CatalogAttachments::default(),
                None
            )
            .is_err()
        );
    }
    #[test]
    fn next_actions_are_checked_even_after_an_external_action() {
        let mut data = document(json!(["3 0 R", "/Fit"]));
        data["qpdf"][1]["obj:5 0 R"]["value"] = json!({"/A": {"/S": "/URI", "/URI": "u:https://example.invalid/", "/Next": [{"/S": "/GoTo", "/D": ["3 0 R", "/Fit"]}]}});
        assert!(validate(&data, &CatalogAttachments::default(), None).is_ok());
        data["qpdf"][1]["obj:5 0 R"]["value"]["/A"]["/Next"][0]["/D"][0] = json!("4 0 R");
        assert!(validate(&data, &CatalogAttachments::default(), None).is_err());
    }
    #[test]
    fn cyclic_actions_and_destination_trees_are_bounded_refusals() {
        let mut data = document(json!(["3 0 R", "/Fit"]));
        data["qpdf"][1]["obj:5 0 R"]["value"] = json!({"/A": "7 0 R"});
        data["qpdf"][1]["obj:7 0 R"] = json!({"value": {"/S": "/URI", "/Next": "7 0 R"}});
        assert!(validate(&data, &CatalogAttachments::default(), None).is_err());
        let mut tree = document(json!("u:missing"));
        tree["qpdf"][1]["obj:1 0 R"]["value"]["/Names"] = json!({"/Dests": "7 0 R"});
        tree["qpdf"][1]["obj:7 0 R"] = json!({"value": {"/Kids": ["7 0 R"]}});
        assert!(validate(&tree, &CatalogAttachments::default(), None).is_err());
    }
    #[test]
    fn attachment_inventory_and_cancellation_are_checked() {
        let mut data = document(json!(["3 0 R", "/Fit"]));
        let attachments = CatalogAttachments {
            names: HashSet::from(["generated.txt".to_owned()]),
            ..CatalogAttachments::default()
        };
        assert!(validate(&data, &attachments, None).is_err());
        data["attachments"] = json!({"generated.txt": {}});
        assert!(validate(&data, &attachments, None).is_ok());
        assert!(validate(&data, &attachments, Some(&AtomicBool::new(true))).is_err());
    }

    #[test]
    fn catalog_associated_files_survive_renumbering_and_cannot_disappear() {
        let mut data = document(json!(["3 0 R", "/Fit"]));
        let objects = &mut data["qpdf"][1];
        objects["obj:1 0 R"]["value"]["/AF"] = json!("7 0 R");
        objects["obj:7 0 R"] = json!({"value": ["8 0 R"]});
        objects["obj:8 0 R"] = json!({"value": {
            "/UF": "u:fixture.dat", "/AFRelationship": "/Data", "/EF": {"/F": "9 0 R"},
        }});
        objects["obj:9 0 R"] =
            json!({"stream": {"dict": {"/Subtype": "/application/octet-stream"}}});
        let inventory = attachment_inventory(&data, None).unwrap();
        assert!(inventory.names.is_empty());
        assert!(!inventory.is_empty());
        assert!(validate(&data, &inventory, None).is_ok());

        let mut output = data.clone();
        let objects = &mut output["qpdf"][1];
        objects["obj:7 0 R"]["value"] = json!(["20 0 R"]);
        objects["obj:20 0 R"] = objects["obj:8 0 R"].take();
        objects["obj:20 0 R"]["value"]["/EF"]["/F"] = json!("21 0 R");
        objects["obj:21 0 R"] = objects["obj:9 0 R"].take();
        assert!(validate(&output, &inventory, None).is_ok());
        output["qpdf"][1]["obj:20 0 R"]["value"]["/AFRelationship"] = json!("/Source");
        assert!(validate(&output, &inventory, None).is_err());
        output["qpdf"][1]["obj:1 0 R"]["value"]["/AF"] = Value::Null;
        assert!(validate(&output, &inventory, None).is_err());
    }
}
