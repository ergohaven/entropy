//! Opt-in, metadata-only native retention diagnostics. Never consumes input/output.
#[cfg(any(target_os = "windows", test))]
use std::time::{Duration, Instant};

/// Enable a bounded diagnostic session explicitly; ordinary launches are unchanged.
pub fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        cfg!(target_os = "windows")
            && std::env::var_os("EFRAME_MEMORY_DIAGNOSTICS").is_some_and(|v| v == "1")
    })
}

#[cfg(any(target_os = "windows", test))]
#[derive(Default)]
pub(crate) struct Sampler {
    last: Option<(Instant, bool)>,
    first: Option<Instant>,
    samples: u16,
}
#[cfg(any(target_os = "windows", test))]
impl Sampler {
    pub(crate) fn due(&mut self, now: Instant, logic_only: bool) -> bool {
        let first = *self.first.get_or_insert(now);
        if self.samples >= 256 || now.duration_since(first) > Duration::from_secs(1200) {
            return false;
        }
        if self.last.is_some_and(|(last, phase)| {
            phase == logic_only && now.duration_since(last) < Duration::from_secs(10)
        }) {
            return false;
        }
        self.last = Some((now, logic_only));
        self.samples += 1;
        true
    }
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PendingSnapshot {
    pending_events: usize,
    pending_events_capacity: usize,
    incoming_events: usize,
    pending_dropped_files: usize,
    output_shapes: usize,
    output_shapes_capacity: usize,
    output_events: usize,
    output_commands: usize,
    output_viewports: usize,
    output_viewport_commands: usize,
    output_texture_updates: usize,
    output_texture_bytes: usize,
    output_texture_frees: usize,
    accesskit_nodes: usize,
}
#[cfg(any(target_os = "windows", test))]
impl PendingSnapshot {
    pub(crate) fn capture(
        pending: &egui::RawInput,
        incoming: &egui::RawInput,
        output: &egui::FullOutput,
    ) -> Self {
        Self {
            pending_events: pending.events.len(),
            pending_events_capacity: pending.events.capacity(),
            incoming_events: incoming.events.len(),
            pending_dropped_files: pending.dropped_files.len(),
            output_shapes: output.shapes.len(),
            output_shapes_capacity: output.shapes.capacity(),
            output_events: output.platform_output.events.len(),
            output_commands: output.platform_output.commands.len(),
            output_viewports: output.viewport_output.len(),
            output_viewport_commands: output
                .viewport_output
                .values()
                .map(|v| v.commands.len())
                .sum(),
            output_texture_updates: output.textures_delta.set.values().map(|d| d.len()).sum(),
            output_texture_bytes: output
                .textures_delta
                .set
                .values()
                .flatten()
                .map(|d| {
                    let size = d.image.size();
                    size[0]
                        .saturating_mul(size[1])
                        .saturating_mul(d.image.bytes_per_pixel())
                })
                .sum(),
            output_texture_frees: output.textures_delta.free.len(),
            accesskit_nodes: output
                .platform_output
                .accesskit_update
                .as_ref()
                .map_or(0, |v| v.nodes.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_diagnostic_cadence_and_phase_changes_are_bounded() {
        let start = Instant::now();
        let mut sampler = Sampler::default();
        assert!(sampler.due(start, false));
        assert!(!sampler.due(start + Duration::from_secs(9), false));
        assert!(sampler.due(start + Duration::from_secs(9), true));
        assert!(!sampler.due(start + Duration::from_secs(18), true));
        assert!(sampler.due(start + Duration::from_secs(19), true));
        assert!(!sampler.due(start + Duration::from_secs(1201), false));
    }

    #[test]
    fn memory_diagnostic_counts_retained_data_without_reading_or_consuming_content() {
        let mut pending = egui::RawInput::default();
        pending.events.reserve(8);
        pending
            .events
            .push(egui::Event::Text("PRIVATE_INPUT_123".into()));
        let incoming = egui::RawInput {
            events: vec![egui::Event::Copy],
            ..Default::default()
        };
        let mut output = egui::FullOutput::default();
        output
            .platform_output
            .commands
            .push(egui::OutputCommand::CopyText(
                "PRIVATE_CLIPBOARD_456".into(),
            ));
        output.textures_delta.push(
            egui::TextureId::Managed(99),
            egui::epaint::ImageDelta::full(
                egui::ColorImage::filled([3, 2], egui::Color32::WHITE),
                egui::TextureOptions::default(),
            ),
        );
        let snapshot = PendingSnapshot::capture(&pending, &incoming, &output);
        assert_eq!(snapshot.pending_events, 1);
        assert_eq!(snapshot.pending_events_capacity, pending.events.capacity());
        assert_eq!(snapshot.incoming_events, 1);
        assert_eq!(snapshot.output_commands, 1);
        assert_eq!(snapshot.output_texture_updates, 1);
        assert_eq!(snapshot.output_texture_bytes, 24);
        let line = format!("{snapshot:?}");
        assert!(!line.contains("PRIVATE_"));
        assert!(
            matches!(&pending.events[0], egui::Event::Text(text) if text == "PRIVATE_INPUT_123")
        );
        assert_eq!(incoming.events.len(), 1);
        assert_eq!(output.platform_output.commands.len(), 1);
        assert_eq!(output.textures_delta.set.len(), 1);
        output.textures_delta.clear();
    }
}
