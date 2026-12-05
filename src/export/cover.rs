//! A book's cover: an image the author made, or, when there is none, a
//! plain one storypnt sets from the title and the author's name, so an
//! ebook never opens on nothing. (OUT-002)
//!
//! storypnt does not change or check the author's image beyond knowing it
//! for a JPEG or a PNG: each store says what size it wants, and takes the
//! cover for its shop window apart from the book.

use super::xml;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    Svg,
}

impl ImageKind {
    pub fn media_type(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
            ImageKind::Svg => "image/svg+xml",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Svg => "svg",
        }
    }

    /// The kind of image `bytes` hold, known by how they begin.
    pub fn of(bytes: &[u8]) -> Option<ImageKind> {
        if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(ImageKind::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(ImageKind::Png)
        } else {
            None
        }
    }
}

/// An image, and what kind it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub kind: ImageKind,
    pub bytes: Vec<u8>,
}

impl Image {
    /// The image in `bytes`, if they are a JPEG or a PNG.
    pub fn read(bytes: Vec<u8>) -> Option<Image> {
        ImageKind::of(&bytes).map(|kind| Image { kind, bytes })
    }
}

/// The plain cover: the title, broken into lines, and the author's name
/// under it, black on white, as an SVG the size of an ebook cover. The
/// title is given as it is set, quotes and all.
pub fn plain(title: &str, author: Option<&str>) -> Image {
    const WIDTH: usize = 1600;
    const HEIGHT: usize = 2560;
    // A long title is set smaller, with more to a line.
    let (size, per_line) = if title.chars().count() <= 48 {
        (150, 16)
    } else {
        (110, 22)
    };
    let lines = broken(title, per_line);
    let leading = size * 6 / 5;
    let top = (HEIGHT * 2 / 5).saturating_sub(lines.len() * leading / 2);
    let mut svg = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"{WIDTH}\" height=\"{HEIGHT}\" \
         viewBox=\"0 0 {WIDTH} {HEIGHT}\">\n<title>{}</title>\n\
         <rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#ffffff\"/>\n",
        xml::text(title)
    );
    for (n, line) in lines.iter().enumerate() {
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"serif\" font-size=\"{size}\" text-anchor=\"middle\" \
             fill=\"#000000\">{}</text>\n",
            WIDTH / 2,
            top + (n + 1) * leading,
            xml::text(line)
        ));
    }
    if let Some(author) = author {
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"serif\" font-size=\"90\" text-anchor=\"middle\" \
             fill=\"#000000\">{}</text>\n",
            WIDTH / 2,
            HEIGHT * 4 / 5,
            xml::text(author)
        ));
    }
    svg.push_str("</svg>\n");
    Image {
        kind: ImageKind::Svg,
        bytes: svg.into_bytes(),
    }
}

/// `text` in lines of about `width` characters, broken between words. A
/// word longer than a line has a line to itself.
fn broken(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_known_by_how_it_begins() {
        assert_eq!(ImageKind::of(&[0xff, 0xd8, 0xff, 0xe0]), Some(ImageKind::Jpeg));
        assert_eq!(ImageKind::of(b"\x89PNG\r\n\x1a\n...."), Some(ImageKind::Png));
        assert_eq!(ImageKind::of(b"GIF89a"), None);
        assert!(Image::read(b"<svg/>".to_vec()).is_none());
    }

    #[test]
    fn a_plain_cover_sets_the_title_in_lines_and_the_author_below() {
        assert_eq!(
            broken("The Salt Stair: a “novel”", 16),
            ["The Salt Stair:", "a “novel”"]
        );
        assert_eq!(
            broken("Unbreakablewordthatgoeson and on", 10),
            ["Unbreakablewordthatgoeson", "and on"]
        );
        let cover = plain("Ledger & Lies", Some("Mira Vance"));
        let svg = String::from_utf8(cover.bytes).unwrap();
        let root = xml::parse(&svg).unwrap();
        assert_eq!(root.name, "svg");
        let texts: Vec<String> = root.find("text").iter().map(|text| text.text()).collect();
        assert_eq!(texts, ["Ledger & Lies", "Mira Vance"]);
        assert_eq!(cover.kind.media_type(), "image/svg+xml");
    }
}
