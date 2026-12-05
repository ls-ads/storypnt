//! The check an EPUB passes before storypnt writes it (OUT-010): the rules
//! of an EPUB 3 package that epubcheck holds a book to and that a writer
//! can break, tried on the files as they are about to be zipped. A book
//! that fails is not written. The fault would be storypnt's, and the
//! author is better told so than handed a file a store refuses.
//!
//! epubcheck itself stays the proof: CI runs it on books storypnt makes.

use std::collections::{HashMap, HashSet};

use super::super::cover::ImageKind;
use super::super::details::is_tag;
use super::super::xml::{self, Element};

const XHTML: &str = "application/xhtml+xml";
const NCX: &str = "application/x-dtbncx+xml";

/// What is wrong with the EPUB made of `files`: each file's path in the
/// archive and its bytes, in the order they are zipped. Nothing, when the
/// book is right.
pub fn problems(files: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut found = Vec::new();
    match files.first() {
        Some((name, bytes)) if name == "mimetype" && bytes.as_slice() == b"application/epub+zip" => {}
        _ => found.push("the first file is not `mimetype` holding `application/epub+zip` alone".to_string()),
    }
    let mut seen = HashSet::new();
    for (name, _) in files {
        if !seen.insert(name.as_str()) {
            found.push(format!("`{name}` is in the archive twice"));
        }
        if !plain_path(name) {
            found.push(format!(
                "`{name}` is not a plain path of letters, digits, `-`, `_` and `.`"
            ));
        }
    }
    let files: HashMap<&str, &[u8]> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    match Package::read(&files) {
        Ok(package) => package.check(&mut found),
        Err(problem) => found.push(problem),
    }
    found
}

/// The package document, and the files it describes.
struct Package<'f> {
    files: &'f HashMap<&'f str, &'f [u8]>,
    /// Its own path, and its folder, which its links are read from.
    path: String,
    folder: String,
    root: Element,
}

/// A file the manifest lists.
struct Item<'p> {
    id: &'p str,
    /// Its path in the archive.
    path: String,
    media_type: &'p str,
    properties: Vec<&'p str>,
}

impl<'f> Package<'f> {
    fn read(files: &'f HashMap<&'f str, &'f [u8]>) -> Result<Package<'f>, String> {
        let container = parsed(files, "META-INF/container.xml")?;
        let rootfile = container
            .find("rootfile")
            .into_iter()
            .find(|rootfile| rootfile.attribute("media-type") == Some("application/oebps-package+xml"))
            .ok_or("META-INF/container.xml names no package document")?;
        let path = rootfile
            .attribute("full-path")
            .ok_or("META-INF/container.xml gives no path for the package document")?
            .to_string();
        let root = parsed(files, &path)?;
        Ok(Package {
            files,
            folder: folder_of(&path).to_string(),
            path,
            root,
        })
    }

    fn check(&self, found: &mut Vec<String>) {
        let root = &self.root;
        if root.name != "package" || root.attribute("version") != Some("3.0") {
            found.push("the package document is not an EPUB 3 package".to_string());
        }
        let mut ids = HashSet::new();
        for id in root.all().into_iter().filter_map(|element| element.attribute("id")) {
            if !ids.insert(id) {
                found.push(format!("the id `{id}` is given twice in the package document"));
            }
        }
        let sections: Vec<&Element> = root.elements().collect();
        let [metadata, manifest, spine, ..] = sections.as_slice() else {
            found.push("the package document does not hold metadata, a manifest and a spine".to_string());
            return;
        };
        if (metadata.name.as_str(), manifest.name.as_str(), spine.name.as_str()) != ("metadata", "manifest", "spine") {
            found
                .push("the package document does not hold metadata, a manifest and a spine, in that order".to_string());
            return;
        }
        let uid = self.metadata(metadata, found);
        let items = self.manifest(manifest, found);
        for cover in metadata
            .elements()
            .filter(|meta| meta.name == "meta" && meta.attribute("name") == Some("cover"))
        {
            let content = cover.attribute("content").unwrap_or_default();
            if !items
                .iter()
                .any(|item| item.id == content && item.media_type.starts_with("image/"))
            {
                found.push(format!(
                    "the cover is given as `{content}`, which is not an image in the manifest"
                ));
            }
        }
        let spine = self.spine(spine, &items, found);
        self.documents(&items, &spine, found);
        self.ncx(&items, uid.as_deref(), found);
        for item in items.iter().filter(|item| item.media_type == "text/css") {
            let css = String::from_utf8_lossy(self.files.get(item.path.as_str()).copied().unwrap_or_default());
            if css.contains("direction") || css.contains("unicode-bidi") {
                found.push(format!(
                    "`{}` sets the direction of text, which EPUB forbids",
                    item.path
                ));
            }
            if css.matches('{').count() != css.matches('}').count() {
                found.push(format!("`{}` does not close every rule it opens", item.path));
            }
        }
    }

    /// The metadata's rules; gives back the book's unique identifier.
    fn metadata(&self, metadata: &Element, found: &mut Vec<String>) -> Option<String> {
        let unique = self.root.attribute("unique-identifier");
        let identifier = metadata
            .elements()
            .find(|element| element.name == "dc:identifier" && element.attribute("id") == unique)
            .map(Element::text)
            .filter(|text| !text.trim().is_empty());
        if identifier.is_none() {
            found.push("the package's unique identifier is not a `dc:identifier` with text".to_string());
        }
        let named =
            |name: &str| -> Vec<&Element> { metadata.elements().filter(|element| element.name == name).collect() };
        let titles = named("dc:title");
        if titles.is_empty() || titles.iter().any(|title| title.text().trim().is_empty()) {
            found.push("the book has no title".to_string());
        }
        if titles.len() > 1 {
            // Kindle takes a second title only beside one marked as the main.
            let main = titles
                .iter()
                .filter(|title| {
                    title
                        .attribute("id")
                        .is_some_and(|id| refined(metadata, id, "title-type").as_deref() == Some("main"))
                })
                .count();
            if main != 1 {
                found.push(format!("the book has {} titles and not one main title", titles.len()));
            }
        }
        let languages = named("dc:language");
        if languages.is_empty() {
            found.push("the book's language is not given".to_string());
        }
        for language in languages {
            if !is_tag(&language.text()) {
                found.push(format!("`{}` is not a language tag", language.text()));
            }
        }
        let modified: Vec<String> = metadata
            .elements()
            .filter(|meta| meta.name == "meta" && meta.attribute("property") == Some("dcterms:modified"))
            .map(Element::text)
            .collect();
        if modified.len() != 1 || !is_utc_time(&modified[0]) {
            found.push("the package does not give one modified date as YYYY-MM-DDThh:mm:ssZ".to_string());
        }
        for element in metadata.elements() {
            let text = element.text();
            if text != text.trim() {
                found.push(format!(
                    "`{}` in the metadata has space at its start or end",
                    element.name
                ));
            }
            if let Some(target) = element.attribute("refines") {
                let named = target.strip_prefix('#');
                if !named.is_some_and(|id| metadata.elements().any(|other| other.attribute("id") == Some(id))) {
                    found.push(format!(
                        "a `{}` in the metadata refines `{target}`, which is not there",
                        element.name
                    ));
                }
            }
        }
        identifier
    }

    fn manifest<'p>(&self, manifest: &'p Element, found: &mut Vec<String>) -> Vec<Item<'p>> {
        let mut items = Vec::new();
        let mut listed = HashSet::new();
        for item in manifest.elements() {
            let (Some(id), Some(href), Some(media_type)) = (
                item.attribute("id"),
                item.attribute("href"),
                item.attribute("media-type"),
            ) else {
                found.push("an item in the manifest lacks an id, an href or a media type".to_string());
                continue;
            };
            let Some(path) = resolve(&self.folder, href) else {
                found.push(format!("`{href}` in the manifest reaches outside the book"));
                continue;
            };
            if path == self.path {
                found.push("the manifest lists the package document itself".to_string());
            }
            let Some(bytes) = self.files.get(path.as_str()) else {
                found.push(format!("`{path}` is in the manifest but not in the book"));
                continue;
            };
            if !listed.insert(path.clone()) {
                found.push(format!("`{path}` is in the manifest twice"));
            }
            match expected_type(&path) {
                Some(expected) if expected != media_type => {
                    found.push(format!("`{path}` is listed as {media_type}, not {expected}"));
                }
                None => found.push(format!("`{path}` is of a sort storypnt does not write")),
                Some(_) => {}
            }
            let holds = match media_type {
                "image/jpeg" => ImageKind::of(bytes) == Some(ImageKind::Jpeg),
                "image/png" => ImageKind::of(bytes) == Some(ImageKind::Png),
                "image/svg+xml" => parsed(self.files, &path).is_ok_and(|svg| svg.name == "svg"),
                _ => true,
            };
            if !holds {
                found.push(format!("`{path}` does not hold the {media_type} it is listed as"));
            }
            items.push(Item {
                id,
                path,
                media_type,
                properties: item
                    .attribute("properties")
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect(),
            });
        }
        let mut unlisted: Vec<&&str> = self
            .files
            .keys()
            .filter(|name| **name != "mimetype" && !name.starts_with("META-INF/") && **name != self.path)
            .filter(|name| !listed.contains(**name))
            .collect();
        unlisted.sort();
        for name in unlisted {
            found.push(format!("`{name}` is in the book but not in the manifest"));
        }
        let navs: Vec<&Item> = items.iter().filter(|item| item.properties.contains(&"nav")).collect();
        if navs.len() != 1 || navs[0].media_type != XHTML {
            found.push("the manifest does not mark one XHTML file as the navigation document".to_string());
        }
        let covers: Vec<&Item> = items
            .iter()
            .filter(|item| item.properties.contains(&"cover-image"))
            .collect();
        if covers.len() > 1 || covers.iter().any(|cover| !cover.media_type.starts_with("image/")) {
            found.push("the manifest marks more than one cover image, or one that is not an image".to_string());
        }
        items
    }

    /// The spine's rules; gives back the paths of the files it holds, in
    /// reading order.
    fn spine(&self, spine: &Element, items: &[Item], found: &mut Vec<String>) -> Vec<String> {
        if let Some(toc) = spine.attribute("toc")
            && !items.iter().any(|item| item.id == toc && item.media_type == NCX)
        {
            found.push(format!("the spine's toc, `{toc}`, is not an NCX in the manifest"));
        }
        let mut order: Vec<String> = Vec::new();
        let mut linear = 0;
        for itemref in spine.elements() {
            let Some(idref) = itemref.attribute("idref") else {
                found.push("an entry in the spine names nothing".to_string());
                continue;
            };
            match items.iter().find(|item| item.id == idref) {
                None => found.push(format!("the spine names `{idref}`, which is not in the manifest")),
                Some(item) if item.media_type != XHTML => {
                    found.push(format!("the spine holds `{}`, which is not XHTML", item.path));
                }
                Some(item) if order.contains(&item.path) => {
                    found.push(format!("the spine holds `{}` twice", item.path));
                }
                Some(item) => {
                    order.push(item.path.clone());
                    if itemref.attribute("linear") != Some("no") {
                        linear += 1;
                    }
                }
            }
        }
        if linear == 0 {
            found.push("the spine has nothing to read".to_string());
        }
        order
    }

    /// Each XHTML file: well-formed, with a title and ids each given once,
    /// every link reaching a file in the manifest and an id that is there,
    /// and every page linked to in the spine.
    fn documents(&self, items: &[Item], spine: &[String], found: &mut Vec<String>) {
        let mut documents: Vec<(&str, Element)> = Vec::new();
        for item in items.iter().filter(|item| item.media_type == XHTML) {
            match parsed(self.files, &item.path) {
                Ok(root) => documents.push((item.path.as_str(), root)),
                Err(problem) => found.push(problem),
            }
        }
        let mut ids: HashMap<&str, HashSet<&str>> = HashMap::new();
        for (path, root) in &documents {
            if root.name != "html" || root.attribute("xmlns") != Some("http://www.w3.org/1999/xhtml") {
                found.push(format!("`{path}` is not XHTML"));
            }
            if root
                .find("title")
                .first()
                .is_none_or(|title| title.text().trim().is_empty())
            {
                found.push(format!("`{path}` has no title"));
            }
            let mut seen = HashSet::new();
            for element in root.all() {
                if let Some(id) = element.attribute("id")
                    && !seen.insert(id)
                {
                    found.push(format!("the id `{id}` is given twice in `{path}`"));
                }
                if element.name == "script" {
                    found.push(format!("`{path}` holds a script"));
                }
                if element.name == "img" && element.attribute("alt").is_none_or(|alt| alt.trim().is_empty()) {
                    found.push(format!("an image in `{path}` is not described in words"));
                }
            }
            ids.insert(path, seen);
        }
        let listed: HashSet<&str> = items.iter().map(|item| item.path.as_str()).collect();
        for (path, root) in &documents {
            for element in root.all() {
                let target = match element.name.as_str() {
                    "a" | "link" => element.attribute("href"),
                    "img" => element.attribute("src"),
                    _ => None,
                };
                let Some(target) = target else { continue };
                if target.contains("://") || target.starts_with("mailto:") {
                    continue;
                }
                let (file, fragment) = target.split_once('#').unwrap_or((target, ""));
                let full = if file.is_empty() {
                    Some(path.to_string())
                } else {
                    resolve(folder_of(path), file)
                };
                let Some(full) = full.filter(|full| listed.contains(full.as_str())) else {
                    found.push(format!("`{path}` points at `{target}`, which is not in the manifest"));
                    continue;
                };
                if !fragment.is_empty() && !ids.get(full.as_str()).is_some_and(|ids| ids.contains(fragment)) {
                    found.push(format!("`{path}` points at `{target}`, and there is no such id"));
                }
                if element.name == "a" && ids.contains_key(full.as_str()) && !spine.contains(&full) {
                    found.push(format!("`{path}` points at `{full}`, which is not in the spine"));
                }
            }
        }
        let nav = items.iter().find(|item| item.properties.contains(&"nav"));
        if let Some(nav) = nav
            && let Some((path, root)) = documents.iter().find(|(path, _)| *path == nav.path)
        {
            navigation(root, path, spine, found);
        }
    }

    /// The NCX, for readers of EPUB 2, if there is one: the same
    /// identifier as the package, and its entries labelled, in order, and
    /// pointing into the book.
    fn ncx(&self, items: &[Item], uid: Option<&str>, found: &mut Vec<String>) {
        let Some(item) = items.iter().find(|item| item.media_type == NCX) else {
            return;
        };
        let root = match parsed(self.files, &item.path) {
            Ok(root) => root,
            Err(problem) => return found.push(problem),
        };
        let named = root
            .find("meta")
            .into_iter()
            .find(|meta| meta.attribute("name") == Some("dtb:uid"))
            .and_then(|meta| meta.attribute("content"));
        if named != uid {
            found.push("the NCX names the book by another identifier than the package does".to_string());
        }
        let points = root.find("navPoint");
        if points.is_empty() {
            found.push("the NCX lists nothing".to_string());
        }
        let listed: HashSet<&str> = items.iter().map(|item| item.path.as_str()).collect();
        for (n, point) in points.iter().enumerate() {
            if point.attribute("playOrder") != Some((n + 1).to_string().as_str()) {
                found.push(format!("the NCX's entry {} is not in play order", n + 1));
            }
            let label = point.elements().find(|element| element.name == "navLabel");
            if label.is_none_or(|label| label.text().trim().is_empty()) {
                found.push(format!("the NCX's entry {} has no label", n + 1));
            }
            let source = point
                .elements()
                .find(|element| element.name == "content")
                .and_then(|content| content.attribute("src"))
                .and_then(|src| resolve(folder_of(&item.path), src.split('#').next().unwrap_or(src)));
            if !source.is_some_and(|source| listed.contains(source.as_str())) {
                found.push(format!("the NCX's entry {} points at nothing in the book", n + 1));
            }
        }
    }
}

/// The navigation document's rules: one list of contents, no more than
/// two levels deep for Kindle, every entry labelled, in reading order;
/// every landmark says what it is.
fn navigation(root: &Element, path: &str, spine: &[String], found: &mut Vec<String>) {
    let navs = root.find("nav");
    let tocs: Vec<&&Element> = navs.iter().filter(|nav| has_type(nav, "toc")).collect();
    let [toc] = tocs.as_slice() else {
        return found.push(format!(
            "the navigation document has {} lists of contents, not one",
            tocs.len()
        ));
    };
    let Some(list) = toc.elements().find(|element| element.name == "ol") else {
        return found.push("the list of contents has no `ol`".to_string());
    };
    entries(list, found);
    if depth(list) > 2 {
        found.push("the contents go more than two levels deep, which Kindle does not take".to_string());
    }
    let mut last = 0;
    for link in list.find("a") {
        let place = link
            .attribute("href")
            .and_then(|href| resolve(folder_of(path), href.split('#').next().unwrap_or(href)))
            .and_then(|full| spine.iter().position(|read| *read == full));
        if let Some(place) = place {
            if place < last {
                found.push("the contents are not in reading order".to_string());
            }
            last = place;
        }
    }
    for landmarks in navs.iter().filter(|nav| has_type(nav, "landmarks")) {
        if landmarks
            .find("a")
            .iter()
            .any(|link| link.attribute("epub:type").is_none())
        {
            found.push("a landmark does not say what it is".to_string());
        }
    }
}

/// Each entry of a list of contents: an `li` labelled by a link or a span,
/// with any list under it checked alike.
fn entries(list: &Element, found: &mut Vec<String>) {
    if list.elements().next().is_none() {
        found.push("a list in the contents is empty".to_string());
    }
    for entry in list.elements() {
        let label = entry.elements().next();
        let labelled = label.is_some_and(|label| {
            ((label.name == "a" && label.attribute("href").is_some()) || label.name == "span")
                && !label.text().trim().is_empty()
        });
        if entry.name != "li" || !labelled {
            found.push("an entry in the contents has no label".to_string());
        }
        for under in entry.elements().filter(|element| element.name == "ol") {
            entries(under, found);
        }
    }
}

/// How many levels deep a list of contents goes.
fn depth(list: &Element) -> usize {
    1 + list
        .elements()
        .flat_map(Element::elements)
        .filter(|element| element.name == "ol")
        .map(depth)
        .max()
        .unwrap_or(0)
}

fn has_type(element: &Element, kind: &str) -> bool {
    element
        .attribute("epub:type")
        .is_some_and(|types| types.split_whitespace().any(|named| named == kind))
}

/// The text of the `meta` that refines the element with `id` by `property`.
fn refined(metadata: &Element, id: &str, property: &str) -> Option<String> {
    metadata
        .elements()
        .find(|meta| {
            meta.name == "meta"
                && meta.attribute("refines").and_then(|target| target.strip_prefix('#')) == Some(id)
                && meta.attribute("property") == Some(property)
        })
        .map(Element::text)
}

/// The XML in the file at `path`.
fn parsed(files: &HashMap<&str, &[u8]>, path: &str) -> Result<Element, String> {
    let bytes = files.get(path).ok_or_else(|| format!("there is no `{path}`"))?;
    let text = std::str::from_utf8(bytes).map_err(|_| format!("`{path}` is not UTF-8"))?;
    xml::parse(text).map_err(|problem| format!("`{path}` is not well-formed XML: {problem}"))
}

/// The folder a file is in, with its `/`, or nothing at the top.
fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..=at])
}

/// The path in the archive that `href` names from `folder`; `None` if it
/// climbs out of the archive.
fn resolve(folder: &str, href: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// A path any reader and any store takes: ASCII letters, digits and
/// `-_.`, in folders, with no folder empty or climbing out.
fn plain_path(path: &str) -> bool {
    path.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The media type a file of storypnt's must be listed as, by its ending.
fn expected_type(path: &str) -> Option<&'static str> {
    let ending = path.rsplit_once('.').map(|(_, ending)| ending)?;
    Some(match ending {
        "xhtml" => XHTML,
        "css" => "text/css",
        "ncx" => NCX,
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

/// Whether `text` is a moment as `dcterms:modified` must be written:
/// 2026-12-05T14:03:09Z.
fn is_utc_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 20
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 | 16 => *byte == b':',
            19 => *byte == b'Z',
            _ => byte.is_ascii_digit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_read_from_the_folder_it_is_written_in() {
        assert_eq!(
            resolve("EPUB/", "images/cover.png").as_deref(),
            Some("EPUB/images/cover.png")
        );
        assert_eq!(resolve("EPUB/text/", "../style.css").as_deref(), Some("EPUB/style.css"));
        assert_eq!(resolve("", "../out"), None);
        assert!(plain_path("EPUB/chapter-01.xhtml"));
        assert!(!plain_path("EPUB/my chapter.xhtml"));
        assert!(!plain_path("EPUB/caf\u{e9}.xhtml"));
        assert!(!plain_path("/EPUB/a.xhtml"));
        assert!(is_utc_time("2026-12-05T14:03:09Z"));
        assert!(!is_utc_time("2026-12-05"));
    }
}
