//! Format renderers. Visibility is `pub(crate)` so export cannot bypass [`crate::export_with_gate`].

pub(crate) fn render_placeholder() -> Vec<u8> {
    b"billbridge-export-placeholder".to_vec()
}
