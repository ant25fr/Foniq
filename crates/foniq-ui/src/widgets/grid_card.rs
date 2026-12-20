//! A Grid's card in the device chain; the patch itself opens over the
//! workspace. The instrument's card is wide, as Bitwig's Poly Grid panel: the
//! patch in miniature beside the device's own pitch, glide, LFO, pitch
//! envelope and output, in the bands the tabbed instrument cards share. A
//! Grid FX's card is the miniature alone.

use foniq_core::grid::{GridPatch, ModuleKind};
use foniq_core::id::TrackId;
use foniq_instruments::grid::param;
use iced::widget::{button, canvas, column, container, row, text};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::grid::{GridMsg, GridTarget};
use crate::domains::instrument_card::InstrumentPanel;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::Param;
use crate::widgets::grid_art::{module_color, PatchMap};
use crate::widgets::instrument_bands::{
    arrange, BandCard, Form, Group, PlotKind, Tier, FULL_W, MAX_W, MEDIUM_W, PAD,
};

/// A Grid FX's card.
pub const WIDTHS: CardWidths = CardWidths {
    compact: 190.0,
    medium: 200.0,
    expanded: 220.0,
    max: 220.0,
};

/// The instrument's card: never so narrow that its way into the patch is cut
/// off beside the first tab's knobs.
pub const INSTRUMENT_WIDTHS: CardWidths = CardWidths {
    compact: 600.0,
    medium: MEDIUM_W,
    expanded: FULL_W,
    max: MAX_W,
};

const OPEN_W: f32 = 84.0;
const PAGES: [&str; 2] = ["Voice", "Modulation"];

fn open_button<'a>(target: GridTarget) -> Element<'a, Message> {
    let open = button(text("Open Grid").size(11))
        .on_press(Message::Grid(GridMsg::Open(target)))
        .padding([3, 10])
        .style(control_style::style(None));
    crate::widgets::help::help(open, "Open the patch to add modules and draw cables")
}

fn patch_map<'a>(target: GridTarget, patch: &GridPatch) -> Element<'a, Message> {
    canvas(PatchMap {
        patch: patch.clone(),
        open: Message::Grid(GridMsg::Open(target)),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// What a patch holds, as the Grid FX card words it.
fn counted(modules: usize, cables: usize) -> String {
    let s = |count: usize| if count == 1 { "" } else { "s" };
    format!(
        "{modules} module{} · {cables} cable{}",
        s(modules),
        s(cables)
    )
}

/// A Grid FX's card.
pub fn body<'a>(target: GridTarget, patch: Option<&GridPatch>) -> Element<'a, Message> {
    let empty = GridPatch::default();
    let patch = patch.unwrap_or(&empty);
    let summary = text(counted(
        patch.modules.len(),
        patch.cables.len() + patch.mods.len(),
    ))
    .size(11)
    .color(th::text_dim());
    container(
        column![patch_map(target, patch), summary, open_button(target)]
            .spacing(6)
            .align_x(Alignment::Center),
    )
    .padding(8)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[derive(Clone, Copy)]
pub enum Plot {
    Patch,
}

impl PlotKind for Plot {
    fn centrepiece(self) -> bool {
        false
    }

    fn weight(self) -> f32 {
        3.0
    }
}

pub struct GridView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub patch: &'a GridPatch,
    pub accent: Color,
    pub panel: InstrumentPanel,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> GridView<'a> {
    fn target(&self) -> GridTarget {
        GridTarget {
            track_id: self.track_id,
            effect_id: None,
        }
    }

    fn page(&self) -> usize {
        self.panel.page.min(PAGES.len() - 1)
    }

    fn patch_group(&self) -> Group<'a, Plot> {
        Group {
            title: "Patch",
            note: None,
            switch: Some(open_button(self.target())),
            choices: Vec::new(),
            plot: Some(Plot::Patch),
            knobs: Vec::new(),
        }
    }

    fn pitch_group(&self) -> Group<'a, Plot> {
        Group {
            title: "Pitch",
            note: None,
            switch: None,
            choices: Vec::new(),
            plot: None,
            knobs: vec![param::PITCH, param::FINE, param::GLIDE],
        }
    }

    fn envelope_group(&self) -> Group<'a, Plot> {
        Group {
            title: "Pitch Env",
            note: None,
            switch: None,
            choices: Vec::new(),
            plot: None,
            knobs: vec![param::ENV_PITCH, param::ENV_DECAY],
        }
    }

    fn output_group(&self) -> Group<'a, Plot> {
        Group {
            title: "Output",
            note: None,
            switch: None,
            choices: Vec::new(),
            plot: None,
            knobs: vec![param::VELOCITY, param::VOLUME],
        }
    }

    /// A wide card shows everything at once; a narrower one, a tab at a time.
    fn groups(&self, tier: Tier) -> Vec<Group<'a, Plot>> {
        if tier == Tier::Full {
            return self.every_group();
        }
        match self.page() {
            0 => vec![self.patch_group(), self.pitch_group(), self.output_group()],
            _ => vec![self.envelope_group()],
        }
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let tier = Tier::for_width(size.width);
        match arrange(size, None) {
            // The shortest card keeps the way into the patch beside its line.
            Form::Line => {
                let line = Size::new((size.width - OPEN_W - PAD).max(0.0), size.height);
                row![
                    container(open_button(self.target()))
                        .width(OPEN_W + PAD)
                        .padding([0.0, PAD])
                        .center_y(Length::Fill),
                    container(self.frame(line, Form::Line, &[], 0, Vec::new())).width(line.width),
                ]
                .into()
            }
            form @ (Form::Band(height) | Form::Overview(height)) => {
                let bands = vec![(self.groups(tier), height)];
                let (pages, page): (&[&str], usize) = if tier == Tier::Full {
                    (&PAGES[..1], 0)
                } else {
                    (&PAGES, self.page())
                };
                self.frame(size, form, pages, page, bands)
            }
        }
    }
}

impl<'a> BandCard<'a> for GridView<'a> {
    type Plot = Plot;

    fn track_id(&self) -> TrackId {
        self.track_id
    }

    fn accent(&self) -> Color {
        self.accent
    }

    fn line_part(&self) -> usize {
        self.panel.line_part
    }

    /// Each group's knobs take the colour of the module that does the same.
    fn param(&self, index: usize) -> Param<'a> {
        let family = match index {
            param::PITCH | param::FINE | param::GLIDE => ModuleKind::Oscillator,
            param::VOLUME | param::VELOCITY => ModuleKind::Output,
            _ => ModuleKind::Envelope,
        };
        let param = Param::new(
            self.track_id,
            self.device,
            index,
            module_color(family),
            self.entry,
        );
        match index {
            param::ENV_PITCH => param.label("Amount"),
            param::ENV_DECAY => param.label("Decay"),
            _ => param,
        }
    }

    fn plot(&self, plot: Plot) -> Element<'a, Message> {
        match plot {
            Plot::Patch => patch_map(self.target(), self.patch),
        }
    }

    fn every_group(&self) -> Vec<Group<'a, Plot>> {
        vec![
            self.patch_group(),
            self.pitch_group(),
            self.envelope_group(),
            self.output_group(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use iced::{mouse, Theme};

    #[test]
    fn one_cable_is_not_cables() {
        assert_eq!(super::counted(2, 1), "2 modules · 1 cable");
        assert_eq!(super::counted(1, 0), "1 module · 0 cables");
    }

    use super::*;

    #[test]
    fn every_control_of_the_instrument_is_on_its_card() {
        let track = {
            let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Keys".into(), 2);
            track.has_instrument = true;
            track.instrument_kind = Some(foniq_core::midi::InstrumentKind::Grid);
            track
        };
        let patch = GridPatch::instrument();
        let view = GridView {
            track_id: track.id,
            device: DeviceParams::instrument(&track).unwrap(),
            patch: &patch,
            accent: Color::WHITE,
            panel: InstrumentPanel::default(),
            entry: None,
        };
        let mut shown: Vec<usize> = view
            .every_group()
            .iter()
            .flat_map(|group| {
                group
                    .choices
                    .iter()
                    .map(|choice| choice.0)
                    .chain(group.knobs.iter().copied())
            })
            .collect();
        shown.sort_unstable();
        assert_eq!(shown, (0..param::COUNT).collect::<Vec<_>>());
    }

    /// The cards and the editor's surface as pictures, to look at without a
    /// window:
    /// `FONIQ_CARD_SHOTS=<folder> cargo test -p foniq-ui grid_pictures -- --ignored`
    #[test]
    #[ignore = "writes pictures for a person to look at"]
    fn grid_pictures() {
        let Some(folder) = std::env::var_os("FONIQ_CARD_SHOTS") else {
            return;
        };
        let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Keys".into(), 2);
        track.has_instrument = true;
        track.instrument_kind = Some(foniq_core::midi::InstrumentKind::Grid);
        let patch = GridPatch::instrument();
        let mut every = GridPatch::default();
        for (index, kind) in ModuleKind::ADDABLE.into_iter().enumerate() {
            every.add(
                kind,
                20.0 + (index % 6) as f32 * 170.0,
                20.0 + (index / 6) as f32 * 190.0,
            );
        }
        let device = DeviceParams::instrument(&track).unwrap();
        for (width, height, page) in [
            (1_100u32, 170u32, 0),
            (1_300, 250, 0),
            (760, 170, 0),
            (760, 170, 1),
            (600, 170, 0),
            (600, 170, 1),
            (600, 68, 0),
        ] {
            let size = Size::new(width as f32, height as f32);
            let view = GridView {
                track_id: track.id,
                device,
                patch: &patch,
                accent: Color::from_rgb8(0x4f, 0xb3, 0xff),
                panel: InstrumentPanel {
                    page,
                    ..InstrumentPanel::default()
                },
                entry: None,
            }
            .view(size);
            picture(
                &folder,
                view,
                size,
                &format!("card-{width}x{height}-{page}"),
            );
        }
        let target = GridTarget {
            track_id: track.id,
            effect_id: None,
        };
        for (name, patch) in [("editor", &patch), ("every-module", &every)] {
            let size = Size::new(1_040.0, 420.0);
            let view = canvas(crate::widgets::grid_editor::GridCanvas {
                patch,
                target,
                gestures: Default::default(),
                seen: None,
                selected: None,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
            picture(&folder, view, size, name);
        }
        let size = Size::new(220.0, 170.0);
        picture(&folder, body(target, Some(&patch)), size, "effect-card");
    }

    fn picture(folder: &std::ffi::OsStr, view: Element<'_, Message>, size: Size, name: &str) {
        use iced_runtime::user_interface::{Cache, UserInterface};
        let (width, height) = (size.width as u32, size.height as u32);
        let view: Element<'_, Message> = container(view)
            .style(|_| container::Style {
                background: Some(crate::theme::bg_surface().into()),
                ..Default::default()
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
        ));
        let mut interface = UserInterface::build(view, size, Cache::default(), &mut renderer);
        interface.draw(
            &mut renderer,
            &Theme::Dark,
            &iced::advanced::renderer::Style {
                text_color: crate::theme::text(),
            },
            mouse::Cursor::Unavailable,
        );
        let iced::Renderer::Secondary(software) = &mut renderer else {
            panic!("the software renderer");
        };
        let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
        software.draw::<&str>(
            &mut pixmap.as_mut(),
            &mut tiny_skia::Mask::new(width, height).unwrap(),
            &iced_tiny_skia::graphics::Viewport::with_physical_size(Size::new(width, height), 1.0),
            &[iced::Rectangle::with_size(size)],
            Color::BLACK,
            &[],
        );
        let path = std::path::Path::new(folder).join(format!("{name}.png"));
        pixmap.save_png(path).unwrap();
    }
}
