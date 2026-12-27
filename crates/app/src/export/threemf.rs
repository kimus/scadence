use std::io::{self, Seek, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::mesh::IndexedBody;

const MODEL_PART: &str = "3D/3dmodel.model";
const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>"#,
    "</Types>",
);
const RELATIONSHIPS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/>"#,
    "</Relationships>",
);

pub(super) fn write(writer: &mut (impl Write + Seek), bodies: &[IndexedBody]) -> io::Result<()> {
    let mut zip = ZipWriter::new(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("[Content_Types].xml", options)?;
    zip.write_all(CONTENT_TYPES.as_bytes())?;
    zip.start_file("_rels/.rels", options)?;
    zip.write_all(RELATIONSHIPS.as_bytes())?;
    zip.start_file(MODEL_PART, options)?;
    writeln!(zip, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    writeln!(
        zip,
        r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">"#
    )?;
    writeln!(zip, "<resources>")?;
    for (index, body) in bodies.iter().enumerate() {
        let id = index + 1;
        write!(zip, r#"<object id="{id}" type="model" name=""#)?;
        write_attribute(&mut zip, &body.name)?;
        writeln!(zip, r#""><mesh><vertices>"#)?;
        for &[x, y, z] in &body.mesh.vertices {
            writeln!(zip, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#)?;
        }
        writeln!(zip, "</vertices><triangles>")?;
        for &[a, b, c] in &body.mesh.faces {
            writeln!(zip, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#)?;
        }
        writeln!(zip, "</triangles></mesh></object>")?;
    }
    writeln!(zip, "</resources><build>")?;
    for id in 1..=bodies.len() {
        writeln!(zip, r#"<item objectid="{id}"/>"#)?;
    }
    writeln!(zip, "</build></model>")?;
    zip.finish()?;
    Ok(())
}

fn write_attribute(writer: &mut impl Write, value: &str) -> io::Result<()> {
    for ch in value.chars() {
        let escaped = match ch {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\'' => "&apos;",
            '\t' => "&#9;",
            '\n' => "&#10;",
            '\r' => "&#13;",
            '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}' => {
                write!(writer, "{ch}")?;
                continue;
            }
            _ => {
                return Err(io::Error::other(
                    "Body name contains an invalid XML character",
                ));
            }
        };
        writer.write_all(escaped.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use super::*;
    use crate::export::mesh::IndexedMesh;

    #[test]
    fn package_preserves_named_objects_in_millimeters() {
        let triangle = |x, name: &str| IndexedBody {
            name: name.into(),
            mesh: IndexedMesh {
                vertices: vec![[x, 0., 0.], [x + 1., 0., 0.], [x, 1., 0.]],
                faces: vec![[0, 1, 2]],
            },
        };
        let mut bytes = Cursor::new(Vec::new());
        write(
            &mut bytes,
            &[triangle(0., "Péça <A> & \"B\""), triangle(22., "Separate")],
        )
        .unwrap();
        let mut archive = zip::ZipArchive::new(bytes).unwrap();
        assert_eq!(archive.len(), 3);
        let mut read = |name| {
            let mut xml = String::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            xml
        };
        assert!(read("[Content_Types].xml").contains("3dmanufacturing-3dmodel+xml"));
        assert!(read("_rels/.rels").contains("/3D/3dmodel.model"));
        let xml = read(MODEL_PART);
        assert!(xml.contains(r#"unit="millimeter""#));
        assert!(xml.contains(r#"name="Péça &lt;A&gt; &amp; &quot;B&quot;""#));
        assert!(xml.contains(r#"name="Separate""#));
        assert!(xml.contains(r#"<vertex x="22" y="0" z="0"/>"#));
        assert_eq!(xml.matches("<object ").count(), 2);
        assert!(xml.contains(r#"<item objectid="1"/>"#) && xml.contains(r#"<item objectid="2"/>"#));
    }
}
