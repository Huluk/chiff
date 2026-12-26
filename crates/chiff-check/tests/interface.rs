//! `doc/interface/`: what `chiff` offers a caller, a file for each public
//! module, written from its source.
//!
//! Source is read by its syntax alone: what `lib.rs` declares and re-exports
//! is followed to where it is defined. An item made by a macro would be
//! missed, and is refused where a re-export names it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

use syn::{
    Attribute, Field, Fields, File, FnArg, GenericArgument, ImplItem, Item, ItemImpl, Pat,
    PathArguments, Signature, Type, UseTree, Visibility, parse_quote,
};

const HEADER: &str = "\
// What this module offers a caller: every public type, function and constant,
// without documentation or bodies. An overview to read, not compiled; how
// things work is in rustdoc.
//
// Written from the source, not by hand. After a change to the interface:
//
//     CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface
//
// Left out: attributes, among them `#[non_exhaustive]`, which nearly every type
// has; the values of a type's constants; the traits Debug, Display, Error,
// Clone, Copy, PartialEq, Eq, PartialOrd, Ord and Hash; and what is outside
// semver (the features `tuning` and `testing`, hidden items).
";

/// Traits left out, as the header says.
const LEFT_OUT: [&str; 10] = [
    "Debug",
    "Display",
    "Error",
    "Clone",
    "Copy",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
];

/// The files in the order a reader meets them; any others follow.
const ORDER: [&str; 9] = [
    "renderer",
    "sound",
    "instrument",
    "time",
    "timeline",
    "plan",
    "improvise",
    "arrange",
    "error",
];

/// Stands for what is left out: private fields, the value of a constant.
const LEFT: &str = "__left_out";

/// The names of nested modules, none for the root.
type Names = Vec<String>;

struct Module {
    file: PathBuf,
    items: Vec<Item>,
}

/// The modules of a crate by their names, without those of its tests.
struct Source(BTreeMap<Names, Module>);

/// Where an item is defined: its module, and its name there.
type Place = (Names, String);

impl Source {
    fn read(src: &Path) -> Source {
        let mut source = Source(BTreeMap::new());
        source.add(vec![], src.join("lib.rs"), src);
        source
    }

    fn add(&mut self, names: Names, file: PathBuf, folder: &Path) {
        let text = fs::read_to_string(&file).unwrap();
        let File { items, .. } = syn::parse_file(&text).unwrap();
        self.nest(names, file, folder, items);
    }

    fn nest(&mut self, names: Names, file: PathBuf, folder: &Path, items: Vec<Item>) {
        let items: Vec<Item> = items.into_iter().filter(|i| !is_left_out(i)).collect();
        for item in &items {
            let Item::Mod(module) = item else { continue };
            let name = module.ident.to_string();
            let within = folder.join(&name);
            let names = [names.clone(), vec![name.clone()]].concat();
            if let Some((_, items)) = &module.content {
                self.nest(names, file.clone(), &within, items.clone());
                continue;
            }
            let beside = folder.join(format!("{name}.rs"));
            let nested = within.join("mod.rs");
            let file = if beside.exists() { beside } else { nested };
            self.add(names, file, &within);
        }
        self.0.insert(names, Module { file, items });
    }

    /// Where the `path` written in `module` leads, if to an item of this crate.
    fn find(&self, module: &Names, path: &[String]) -> Option<Place> {
        let (name, parents) = path.split_last()?;
        let mut at = module.clone();
        for (i, parent) in parents.iter().enumerate() {
            match parent.as_str() {
                "crate" => at.clear(),
                "self" => {}
                "super" => {
                    at.pop()?;
                }
                _ => {
                    let nested = [at.clone(), vec![parent.clone()]].concat();
                    if self.0.contains_key(&nested) {
                        at = nested;
                    } else if i == 0 {
                        // A module brought in by a `use`.
                        let (mut names, name) = self.find(&at, std::slice::from_ref(parent))?;
                        names.push(name);
                        at = names;
                    } else {
                        return None;
                    }
                }
            }
        }
        let items = &self.0.get(&at)?.items;
        if items
            .iter()
            .any(|item| name_of(item).as_ref() == Some(name))
        {
            return Some((at, name.clone()));
        }
        for item in items {
            let Item::Use(item) = item else { continue };
            for (path, known_as) in uses(&item.tree) {
                let path = match known_as {
                    // A glob: the name, in what it opens.
                    None => [path, vec![name.clone()]].concat(),
                    Some(known_as) if known_as == *name => path,
                    Some(_) => continue,
                };
                if let Some(found) = self.find(&at, &path) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// What a caller reaches in `module`, by the path of the public module
    /// that offers it.
    fn offered(&self, module: &Names, by_path: &mut BTreeMap<Names, Vec<Place>>) {
        for item in &self.0[module].items {
            match item {
                Item::Use(item) if is_public(&item.vis) => {
                    for (path, known_as) in uses(&item.tree) {
                        let known_as = known_as.expect("a public glob is not followed");
                        let place = self
                            .find(module, &path)
                            .unwrap_or_else(|| panic!("{} is not found", path.join("::")));
                        assert_eq!(place.1, known_as, "a public item under another name");
                        by_path.entry(module.clone()).or_default().push(place);
                    }
                }
                Item::Mod(nested) if is_public(&nested.vis) => {
                    let nested = [module.clone(), vec![nested.ident.to_string()]].concat();
                    self.offered(&nested, by_path);
                }
                item if visibility(item).is_some_and(is_public) => {
                    let place = (module.clone(), name_of(item).unwrap());
                    by_path.entry(module.clone()).or_default().push(place);
                }
                _ => {}
            }
        }
    }

    /// The item at `place` as a caller sees it, and what is implemented for
    /// it.
    fn shown(&self, place: &Place) -> Vec<Item> {
        let (module, name) = place;
        let defined = self.0[module].items.iter();
        let mut shown: Vec<Item> = defined
            .filter(|item| name_of(item).as_ref() == Some(name))
            .map(seen)
            .collect();
        assert_eq!(shown.len(), 1, "{name}");
        let (mut own, mut traits) = (vec![], vec![]);
        for (within, module) in &self.0 {
            for item in &module.items {
                let Item::Impl(item) = item else { continue };
                let Type::Path(of) = &*item.self_ty else {
                    continue;
                };
                let is_it =
                    |path: &syn::Path| self.find(within, &names_of(path)).as_ref() == Some(place);
                // `impl TryFrom<Micros> for Duration` is shown with Micros.
                let from_it = self.find(within, &names_of(&of.path)).is_none()
                    && arguments(item).iter().any(|argument| is_it(argument));
                if !is_it(&of.path) && !from_it {
                    continue;
                }
                match implemented(item) {
                    Some(item) if item.trait_.is_none() => own.push(Item::Impl(item)),
                    Some(item) => traits.push(Item::Impl(item)),
                    None => {}
                }
            }
        }
        shown.append(&mut own);
        shown.append(&mut traits);
        shown
    }
}

fn names_of(path: &syn::Path) -> Names {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

/// The types the trait of `item` takes, such as `T` of `From<T>`.
fn arguments(item: &ItemImpl) -> Vec<&syn::Path> {
    let Some((path, _)) = &item.trait_ else {
        return vec![];
    };
    let Some(PathArguments::AngleBracketed(given)) = path.segments.last().map(|s| &s.arguments)
    else {
        return vec![];
    };
    let types = given.args.iter().filter_map(|argument| match argument {
        GenericArgument::Type(Type::Path(of)) => Some(&of.path),
        _ => None,
    });
    types.collect()
}

fn is_public(vis: &Visibility) -> bool {
    matches!(vis, Visibility::Public(_))
}

/// Whether `attrs` hide an item from a caller: a test's, one of a feature
/// outside semver, or hidden from rustdoc.
fn hides(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let mut hides = false;
        if attr.path().is_ident("doc") {
            // A comment is `doc = ".."`, not a list.
            let _ = attr.parse_nested_meta(|meta| {
                hides |= meta.path.is_ident("hidden");
                Ok(())
            });
        } else if attr.path().is_ident("cfg") {
            hides = *attr != parse_quote!(#[cfg(feature = "arrange")]);
        }
        hides
    })
}

fn is_left_out(item: &Item) -> bool {
    hides(match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    })
}

fn visibility(item: &Item) -> Option<&Visibility> {
    Some(match item {
        Item::Const(item) => &item.vis,
        Item::Enum(item) => &item.vis,
        Item::Fn(item) => &item.vis,
        Item::Struct(item) => &item.vis,
        Item::Type(item) => &item.vis,
        Item::Trait(item) => &item.vis,
        Item::Static(item) => &item.vis,
        Item::Union(item) => &item.vis,
        _ => return None,
    })
}

/// The name of an item a caller may be offered.
fn name_of(item: &Item) -> Option<String> {
    let name = match item {
        Item::Const(item) => &item.ident,
        Item::Enum(item) => &item.ident,
        Item::Fn(item) => &item.sig.ident,
        Item::Struct(item) => &item.ident,
        Item::Type(item) => &item.ident,
        Item::Trait(item) => &item.ident,
        Item::Static(item) => &item.ident,
        Item::Union(item) => &item.ident,
        _ => return None,
    };
    Some(name.to_string())
}

/// The paths a `use` brings in, each with the name it gets; none for a glob.
fn uses(tree: &UseTree) -> Vec<(Names, Option<String>)> {
    match tree {
        UseTree::Path(path) => {
            let mut within = uses(&path.tree);
            for (names, _) in &mut within {
                names.insert(0, path.ident.to_string());
            }
            within
        }
        UseTree::Name(name) => vec![(vec![name.ident.to_string()], Some(name.ident.to_string()))],
        UseTree::Rename(name) => {
            vec![(vec![name.ident.to_string()], Some(name.rename.to_string()))]
        }
        UseTree::Glob(_) => vec![(vec![], None)],
        UseTree::Group(group) => group.items.iter().flat_map(uses).collect(),
    }
}

/// `item` without its attributes, its body and its private fields.
fn seen(item: &Item) -> Item {
    let mut item = item.clone();
    match &mut item {
        Item::Const(item) => item.attrs.clear(),
        Item::Type(item) => item.attrs.clear(),
        Item::Fn(item) => {
            item.attrs.clear();
            called(&mut item.sig);
            *item.block = parse_quote!({});
        }
        Item::Struct(item) => {
            item.attrs = default_of(&item.attrs);
            see(&mut item.fields);
        }
        Item::Enum(item) => {
            item.attrs = default_of(&item.attrs);
            for variant in &mut item.variants {
                variant.attrs.retain(|attr| attr.path().is_ident("default"));
                for field in &mut variant.fields {
                    field.attrs.clear();
                }
            }
        }
        _ => panic!("{} is of a kind not written yet", name_of(&item).unwrap()),
    }
    item
}

/// `signature` without the `mut` of its arguments, no matter to a caller.
fn called(signature: &mut Signature) {
    for argument in &mut signature.inputs {
        match argument {
            // Only of `mut self`; that of `&mut self` is kept.
            FnArg::Receiver(me) => me.mutability = None,
            FnArg::Typed(argument) => {
                if let Pat::Ident(name) = &mut *argument.pat {
                    name.mutability = None;
                }
            }
        }
    }
}

/// `#[derive(Default)]`, where `attrs` derive it.
fn default_of(attrs: &[Attribute]) -> Vec<Attribute> {
    let mut derived = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
        attr.parse_nested_meta(|meta| {
            derived |= meta.path.is_ident("Default");
            Ok(())
        })
        .unwrap();
    }
    if derived {
        vec![parse_quote!(#[derive(Default)])]
    } else {
        vec![]
    }
}

fn see(fields: &mut Fields) {
    match fields {
        Fields::Named(fields) => {
            let all = fields.named.len();
            let named = std::mem::take(&mut fields.named);
            fields.named = named.into_iter().filter(|f| is_public(&f.vis)).collect();
            if fields.named.len() < all {
                let private = format!("{{ {LEFT}: () }}");
                let private: syn::FieldsNamed = syn::parse_str(&private).unwrap();
                fields.named.extend(private.named);
            }
        }
        Fields::Unnamed(fields) => {
            for field in &mut fields.unnamed {
                if !is_public(&field.vis) {
                    field.ty = parse_quote!(_);
                    field.vis = Visibility::Inherited;
                }
            }
        }
        Fields::Unit => {}
    }
    let clear = |field: &mut Field| field.attrs.clear();
    fields.iter_mut().for_each(clear);
}

/// `item` with what a caller may use of it, if anything.
fn implemented(item: &ItemImpl) -> Option<ItemImpl> {
    let mut item = item.clone();
    item.attrs.clear();
    if let Some((path, _)) = &item.trait_ {
        let name = &path.segments.last()?.ident;
        if LEFT_OUT.iter().any(|left_out| name == left_out) {
            return None;
        }
        // Its methods are the trait's.
        item.items.retain(|item| matches!(item, ImplItem::Type(_)));
        return Some(item);
    }
    item.items.retain_mut(|item| match item {
        ImplItem::Fn(item) if is_public(&item.vis) && !hides(&item.attrs) => {
            item.attrs.clear();
            called(&mut item.sig);
            item.block = parse_quote!({});
            true
        }
        ImplItem::Const(item) if is_public(&item.vis) && !hides(&item.attrs) => {
            item.attrs.clear();
            item.expr = syn::parse_str(LEFT).unwrap();
            true
        }
        _ => false,
    });
    (!item.items.is_empty()).then_some(item)
}

/// `items` as Rust, but for bodies and values left out: each apart, with what
/// is implemented for it below.
fn written(items: Vec<Item>) -> String {
    let text = prettyplease::unparse(&File {
        shebang: None,
        frontmatter: None,
        attrs: vec![],
        items,
    });
    let mut lines: Vec<String> = vec![];
    let mut in_signature = false;
    let left_out = format!(" = {LEFT};");
    for line in text.lines() {
        let start = line.trim_start();
        let margin = &line[..line.len() - start.len()];
        let before = lines.last().map_or("", String::as_str);
        let begins = line.starts_with("pub ") || line.starts_with("#[");
        if begins && !before.is_empty() && !before.starts_with("#[") {
            lines.push(String::new());
        }
        in_signature |= start.starts_with("pub fn ") || start.starts_with("pub const fn ");
        let empty = line.strip_suffix(" {}");
        if start.starts_with(LEFT) {
            let more = lines.last().is_some_and(|line| line.ends_with(','));
            let and = if more { "and " } else { "" };
            lines.push(format!("{margin}// {and}private fields"));
        } else if let Some(constant) = line.strip_suffix(&left_out) {
            lines.push(format!("{constant};"));
        } else if let Some(empty) = empty.filter(|_| in_signature || line.starts_with("impl ")) {
            lines.push(format!("{empty};"));
            in_signature = false;
        } else {
            lines.push(line.to_owned());
        }
    }
    lines.join("\n")
}

/// The interface of each public module, by its name; the crate's own is
/// `chiff`.
fn interfaces(src: &Path) -> BTreeMap<String, String> {
    let source = Source::read(src);
    let mut offered = BTreeMap::new();
    source.offered(&vec![], &mut offered);
    let written = offered.into_iter().map(|(public, places)| {
        let path = [vec!["chiff".to_owned()], public].concat();
        let feature = match path.last().unwrap().as_str() {
            "arrange" => ", with the feature `arrange`",
            _ => "",
        };
        let text = format!("// {}{feature}\n//\n{HEADER}", path.join("::"));
        let listed = listed(&source, src, places);
        (path.last().unwrap().clone(), text + &listed)
    });
    written.collect()
}

/// The items at `places`, by the file each is defined in, in the order of its
/// items.
fn listed(source: &Source, src: &Path, places: Vec<Place>) -> String {
    let mut by_module: BTreeMap<(usize, Names), Vec<Place>> = BTreeMap::new();
    for place in places {
        let first = place.0.first().map_or("", String::as_str);
        let order = ORDER.iter().position(|name| *name == first);
        let key = (order.unwrap_or(ORDER.len()), place.0.clone());
        by_module.entry(key).or_default().push(place);
    }
    let mut text = String::new();
    for ((_, module), mut places) in by_module {
        let Module { file, items } = &source.0[&module];
        places.sort_by_key(|(_, name)| {
            let mut items = items.iter();
            items.position(|item| name_of(item).as_ref() == Some(name))
        });
        let file = file.strip_prefix(src).unwrap();
        let file: Vec<_> = file.iter().map(|part| part.to_string_lossy()).collect();
        let items = places.iter().flat_map(|place| source.shown(place));
        text += &format!("\n// {}\n\n{}\n", file.join("/"), written(items.collect()));
    }
    text
}

#[test]
fn the_interface_is_written_down() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("doc/interface");
    let now = interfaces(&root.join("crates/chiff/src"));
    let writes = env::var_os("CHIFF_WRITE_INTERFACE").is_some();
    for (module, now) in &now {
        let file = folder.join(format!("{module}.rs"));
        if writes {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&file, now).unwrap();
        }
        let kept = fs::read_to_string(&file).unwrap_or_default();
        // Checked out on Windows, it may have other line ends.
        let kept: Vec<&str> = kept.lines().collect();
        let now: Vec<&str> = now.lines().collect();
        if let Some(at) = (0..kept.len().max(now.len())).find(|&i| kept.get(i) != now.get(i)) {
            panic!(
                "doc/interface/{module}.rs is not the interface from line {} on:\n  \
                 there: {}\n  now:   {}\n\
                 If it was meant to change, write it anew:\n  \
                 CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface",
                at + 1,
                kept.get(at).unwrap_or(&"(its end)"),
                now.get(at).unwrap_or(&"(its end)"),
            );
        }
    }
    for file in fs::read_dir(&folder).unwrap() {
        let file = file.unwrap().path();
        let module = file.file_stem().unwrap().to_string_lossy();
        assert!(
            now.contains_key(&*module),
            "{} is of no public module: delete it",
            file.display()
        );
    }
}
