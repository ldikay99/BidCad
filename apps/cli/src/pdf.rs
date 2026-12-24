//! The reader of PDF plans behind the commands `pdf.*`, for the command line and the MCP server.

use bidcad_engine::cmd::pdf::PdfReader;
use bidcad_pdf::{Document, PdfPicture};

pub fn reader() -> PdfReader {
    PdfReader {
        sheets: |bytes, password, which| {
            let file = Document::open(bytes, password).map_err(|e| e.to_string())?;
            if which.is_empty() {
                return file.sheets(&mut |_| true).map_err(|e| e.to_string());
            }
            let mut list = file.summary();
            for n in which {
                list.sheets.push(file.sheet(*n, &mut |_| true).map_err(|e| e.to_string())?);
            }
            Ok(list)
        },
        picture: |bytes, password, sheet, side| {
            let p = Document::open(bytes, password).and_then(|f| f.picture(sheet, side)).map_err(|e| e.to_string())?;
            Ok((PdfPicture { sheet, width: p.width, height: p.height }, p.rgba))
        },
        convert: |bytes, o| Document::open(bytes, o.password.as_deref()).and_then(|f| f.convert(o, &mut |_| true)).map_err(|e| e.to_string()),
    }
}
