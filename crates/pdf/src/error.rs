/// Why a file or a sheet cannot be read, in words for the person. [`PdfError::code`] is for programs.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PdfError {
    #[error("This is not a PDF file.")]
    NotPdf,
    #[error("The PDF file is damaged and cannot be read.")]
    Damaged,
    #[error("The PDF file is protected. Give its password to open it.")]
    Password,
    #[error("That is not the password of this PDF file.")]
    WrongPassword,
    #[error("The PDF file is protected in a way that cannot be opened here.")]
    Protection,
    #[error("The PDF file is too large: {0} MB, and at most {1} MB can be read.")]
    TooLarge(usize, usize),
    #[error("The PDF file has {count} sheets: there is no sheet {sheet}.")]
    NoSheet { sheet: u32, count: usize },
    #[error("Sheet {sheet} cannot be read: {why}.")]
    Sheet { sheet: u32, why: String },
    #[error("Stopped.")]
    Stopped,
}

pub type Result<T> = std::result::Result<T, PdfError>;

impl PdfError {
    /// A word that stays the same whatever the message says.
    pub fn code(&self) -> &'static str {
        match self {
            PdfError::NotPdf => "not-pdf",
            PdfError::Damaged => "damaged",
            PdfError::Password => "password",
            PdfError::WrongPassword => "wrong-password",
            PdfError::Protection => "protection",
            PdfError::TooLarge(..) => "too-large",
            PdfError::NoSheet { .. } => "no-sheet",
            PdfError::Sheet { .. } => "sheet",
            PdfError::Stopped => "stopped",
        }
    }
}
