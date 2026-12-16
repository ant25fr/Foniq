//! The sample peaks the sampler and drum pad displays draw.

/// Each column's lowest and highest sample when `samples` is drawn
/// `columns` wide.
pub fn column_peaks(samples: &[f32], columns: usize) -> impl Iterator<Item = (f32, f32)> + '_ {
    let per_column = (samples.len() / columns.max(1)).max(1);
    (0..columns)
        .map(move |col| col * per_column)
        .take_while(move |begin| *begin < samples.len())
        .map(move |begin| {
            let end = (begin + per_column).min(samples.len());
            // Stride within the column so huge files stay cheap.
            let stride = ((end - begin) / 64).max(1);
            samples[begin..end]
                .iter()
                .step_by(stride)
                .fold((f32::MAX, f32::MIN), |(min, max), s| {
                    (min.min(*s), max.max(*s))
                })
        })
}
