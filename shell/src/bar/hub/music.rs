//! The song that plays.

use bluecosm_shell::{
    kit::{Colors, Icon},
    players::Wish,
    song_line::SongLine,
};
use iced::{
    Alignment, Element, Length, Theme, border,
    widget::{column, container, image, row},
};

use super::{Message, nothing, round_button, strong};
use crate::Bar;

const COVER: f32 = 116.0;
/// For the names, beside the cover and the buttons
const NAMES: f32 = 282.0;

impl Bar {
    pub fn music(&self, kit: Colors) -> Element<'_, Message> {
        let Some(song) = &self.hub.song else {
            return nothing(kit, "Nothing plays", "Music from any app shows up here.");
        };
        let cover: Element<'_, Message> = match &song.cover {
            Some(cover) => image(cover.clone())
                .width(COVER)
                .height(COVER)
                .border_radius(14)
                .into(),
            None => container(kit.sized(Icon::Music, kit.quiet_color(), 32.0))
                .center(COVER)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(kit.hover_color())
                        .border(border::rounded(14))
                })
                .into(),
        };
        let title = kit.fit_in(&song.title, 19.0, NAMES, kit.strong());
        let artist = kit.fit_in(&song.artist, 14.0, NAMES, kit.font());
        let names = column![
            strong(kit, title, 19.0),
            kit.words(artist, 14.0, kit.quiet_color())
        ];
        let play = if song.is_playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let previous = song.has_previous.then_some(Message::Ask(Wish::Previous));
        let next = song.has_next.then_some(Message::Ask(Wish::Next));
        let top = row![
            cover,
            container(names.spacing(4)).width(Length::Fill),
            row![
                round_button(kit, Icon::Previous, (38.0, 18.0), previous),
                round_button(
                    kit,
                    play,
                    (52.0, 26.0),
                    Some(Message::Ask(Wish::PlayOrPause))
                ),
                round_button(kit, Icon::Next, (38.0, 18.0), next),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        ];
        let line = SongLine {
            kit,
            song,
            go: |place| Message::Ask(Wish::Go(place)),
        };
        column![
            top.spacing(22).align_y(Alignment::Center),
            Element::from(line)
        ]
        .spacing(22)
        .into()
    }
}
