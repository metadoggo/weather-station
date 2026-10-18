// Compatibility re-exports for 64-column renderers
pub use super::renderer_64x20::{
    render_frame_64x20, summarize_tomorrow_school_hours, TomorrowSchoolSummary,
};

/// Deprecated: 64x16 panels are superceded by 64x20 panels
#[inline]
pub fn render_frame_64x16(
    buf: &mut super::buffer::MatrixBuffer,
    info: &super::types::CurrentInfo,
    slots: &[super::timeline::ForecastSlot],
    tomorrow_summary: &TomorrowSchoolSummary,
    screen_index: usize,
) {
    render_frame_64x20(buf, info, slots, tomorrow_summary, screen_index);
}
