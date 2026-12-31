//! The song that plays.

use crate::widgets::song_line::SongLine;
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::services::players::Wish;
use bluecosm_ui::widgets::hub::HubSize;
use bluecosm_ui::widgets::hub::SetupExt as _;
use bluecosm_ui::widgets::press::Press;
use iced::{
    Alignment, Element, Length, Theme, border,
    widget::{column, container, image, row},
};

use super::{BODY, Message, nothing, round_button, strong};
use crate::Bar;

/// Between the cover and what is beside it
const APART: f32 = 20.0;
const TITLE: f32 = 16.0;

impl Bar {
    pub fn music(&self, kit: Colors) -> Element<'_, Message> {
        let Some(song) = &self.hub.song else {
            return nothing(
                kit,
                fl!("panel-hub-music-empty-title"),
                fl!("panel-hub-music-empty-body"),
            );
        };
        let size = match self.panel.hub.size {
            HubSize::Small => 104.0,
            HubSize::Medium => 116.0,
            HubSize::Large => 124.0,
        };
        let room = self.panel.hub.room().width - size - APART;
        let cover: Element<'_, Message> = match &song.cover {
            Some(cover) => image(cover.clone())
                .width(size)
                .height(size)
                .border_radius(14)
                .into(),
            None => container(kit.sized(Icon::Music, kit.quiet_color(), 32.0))
                .center(size)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(kit.hover_color())
                        .border(border::rounded(14))
                })
                .into(),
        };
        // It stands back while nothing plays
        let cover = Press::new(cover, None).sized(if song.is_playing { 1.0 } else { 0.92 });
        let title = kit.fit_in(&song.title, TITLE, room, kit.strong());
        let artist = kit.fit_in(&song.artist, BODY, room, kit.font());
        let names = column![
            strong(kit, title, TITLE),
            kit.words(artist, BODY, kit.quiet_color())
        ];
        let play = if song.is_playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let previous = song.has_previous.then_some(Message::Ask(Wish::Previous));
        let next = song.has_next.then_some(Message::Ask(Wish::Next));
        let buttons = row![
            round_button(kit, Icon::Previous, (34.0, 18.0), previous),
            round_button(
                kit,
                play,
                (40.0, 22.0),
                Some(Message::Ask(Wish::PlayOrPause))
            ),
            round_button(kit, Icon::Next, (34.0, 18.0), next),
        ];
        let buttons = container(buttons.spacing(10).align_y(Alignment::Center));
        let buttons = buttons.center_x(Length::Fill);
        let line = SongLine {
            kit,
            song,
            go: |place| Message::Ask(Wish::Go(place)),
        };
        let beside = column![names.spacing(1), Element::from(line), buttons].spacing(5);
        container(
            row![cover, beside]
                .spacing(APART)
                .align_y(Alignment::Center),
        )
        .center_y(Length::Fill)
        .into()
    }
}
