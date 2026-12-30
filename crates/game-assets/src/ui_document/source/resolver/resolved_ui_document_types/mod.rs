//! Resolved UI source inputs ready for conversion.

use super::super::lower::authored_ui_document_lowering::AuthoredUiDocument;

#[derive(Clone, Debug, Default)]
pub(in crate::ui_document::source) struct ResolvedUiRoleAndFragmentDocuments {
    pub(in crate::ui_document::source) roles: Vec<AuthoredUiDocument>,
    pub(in crate::ui_document::source) fragments: Vec<AuthoredUiDocument>,
}
