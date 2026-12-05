//! Read only a file the user chooses. Nothing here calls a provider.
use std::{fs::File, io::Read, path::Path};

const MAX_PDF_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PAGE_BYTES: usize = 1024 * 1024;
const MAX_PAGES: usize = 10;
const MAX_TEXT: usize = 20_000;

pub fn read_resume_pdf(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|_| "Could not open that PDF.")?;
    let meta = file.metadata().map_err(|_| "Could not inspect that PDF.")?;
    if !meta.is_file() || meta.len() > MAX_PDF_BYTES {
        return Err("Choose a PDF under 8 MB, or paste the relevant text.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_PDF_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read that PDF.")?;
    if bytes.len() as u64 > MAX_PDF_BYTES {
        return Err("That PDF is larger than 8 MB.".into());
    }
    extract(&bytes)
}

fn extract(bytes: &[u8]) -> Result<String, String> {
    if !bytes.starts_with(b"%PDF-") {
        return Err("Choose a PDF file.".into());
    }
    let doc = lopdf::Document::load_mem(bytes)
        .map_err(|_| "Could not read that PDF. Paste the text instead.")?;
    if doc.is_encrypted() {
        return Err("That PDF is locked. Paste the text instead.".into());
    }
    let pages: Vec<_> = doc.get_pages().into_keys().collect();
    if pages.is_empty() || pages.len() > MAX_PAGES {
        return Err("Choose a PDF with at most 10 pages, or paste the relevant text.".into());
    }
    let text = doc
        .extract_text_with_limit(&pages, MAX_PAGE_BYTES)
        .map_err(|_| "Could not extract the text. Paste it instead.")?;
    let clean = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err(
            "No selectable text found. Paste your Experience section or a few work facts.".into(),
        );
    }
    if clean.chars().count() > MAX_TEXT {
        return Err("This PDF has too much text. Paste just the relevant experience.".into());
    }
    Ok(clean.to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lopdf::{
        Document, Object, Stream,
        content::{Content, Operation},
        dictionary,
    };

    pub(crate) fn pdf(with_text: bool) -> Vec<u8> {
        let mut d = Document::with_version("1.5");
        let pages = d.new_object_id();
        let font =
            d.add_object(dictionary! {"Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica"});
        let resources = d.add_object(dictionary! {"Font"=>dictionary! {"F1"=>font}});
        let ops = if with_text {
            vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new(
                    "Tj",
                    vec![Object::string_literal(
                        "Synthetic Candidate built a sample API",
                    )],
                ),
                Operation::new("ET", vec![]),
            ]
        } else {
            vec![]
        };
        let content = d.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode().unwrap(),
        ));
        let page=d.add_object(dictionary! {"Type"=>"Page", "Parent"=>pages, "Resources"=>resources, "Contents"=>content});
        d.objects.insert(pages,dictionary!{"Type"=>"Pages", "Kids"=>vec![page.into()], "Count"=>1, "MediaBox"=>vec![0.into(),0.into(),612.into(),792.into()]}.into());
        let catalog = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        d.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        d.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn reads_fictional_export_without_inventing_or_fetching() {
        assert!(
            extract(&pdf(true))
                .unwrap()
                .contains("Synthetic Candidate built a sample API")
        );
    }
    #[test]
    fn scanned_and_invalid_pdf_have_plain_text_fallback() {
        assert!(
            extract(&pdf(false))
                .unwrap_err()
                .contains("No selectable text")
        );
        assert!(extract(b"not a PDF").unwrap_err().contains("Choose a PDF"));
    }
}
