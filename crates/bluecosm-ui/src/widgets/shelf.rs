//! The controls of the Apps page: rows with an icon, and pictures of what X11 apps look like and hear.

use iced::{
    Alignment, Color, Element, Font, Length, Theme, border,
    widget::{button, column, container, row, space, stack, text, text::Wrapping},
};

use crate::apps::Picture;
use crate::kit::{CHECK, Colors, Icon};
use crate::motion::mix;
use crate::widgets::hands::at;
use crate::widgets::page::{EDGE, MEDIUM, SMALL, START, TEXT, Tint};
use crate::widgets::short::Short;
use crate::widgets::switch::between;

/// The icon in front of an app's name, and how far the name is from where it starts
const ICON: f32 = 24.0;
const NAME: f32 = ICON + 10.0;
/// The icon of an app behind the name of what it does
const SMALL_ICON: f32 = 20.0;

/// An app by its icon and its name
#[derive(Clone, Copy)]
pub struct Face<'a> {
    pub icon: Option<&'a Picture>,
    pub name: &'a str,
}

/// An app in the list of all of them
pub struct AppRow<'a, M> {
    pub face: Face<'a>,
    pub value: String,
    pub open: f32,
    pub press: M,
}

/// How X11 apps look: how far each way to scale them is chosen
#[derive(Debug, Clone, Copy)]
pub struct Looks {
    pub games: f32,
    pub apps: f32,
    pub compatible: f32,
}

/// Which keys X11 apps hear, each from 0 to 1
#[derive(Debug, Clone, Copy)]
pub struct Heard {
    pub modifiers: f32,
    pub letters: f32,
    /// Letters only count together with one of the others
    pub together: f32,
    pub mouse: f32,
}

impl Colors {
    fn face<'a, M: 'a>(self, face: Face<'a>, size: f32, words: f32) -> Element<'a, M> {
        row![
            self.app_icon(face.icon, size),
            Short::new(face.name, words, self.font, self.text)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    /// What an app is the default for, and which one it is. None if there is no app for it.
    pub fn default_app<'a, M: Clone + 'a>(
        self,
        name: impl iced::widget::text::IntoFragment<'a>,
        app: Option<(Face<'a>, M)>,
        open: f32,
    ) -> Element<'a, M> {
        let Some((face, press)) = app else {
            let missing = self.words(crate::fl!("common-shelf-not-installed"), MEDIUM, self.quiet);
            let content = row![
                container(self.words(name, TEXT, self.text)).width(Length::Fill),
                missing,
                space().width(14)
            ]
            .spacing(10);
            return container(content)
                .center_y(self.row)
                .padding(iced::padding::left(START).right(EDGE))
                .into();
        };
        let width = if self.is_narrow { 118.0 } else { 280.0 };
        let end = row![
            self.app_icon(face.icon, SMALL_ICON),
            // It leaves room for the arrow and for what the app does
            container(Short::new(face.name, MEDIUM, self.font, self.quiet)).max_width(width),
            self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(self.words(name, TEXT, self.text), end, self.row, press)
    }

    /// The apps to choose from, under a row
    pub fn app_choices<'a, M: Clone + 'a>(
        self,
        apps: impl IntoIterator<Item = (Face<'a>, bool, M)>,
    ) -> Element<'a, M> {
        let rows = apps.into_iter().map(|(face, on, message)| {
            let check: Element<'a, M> = if on {
                self.sized(Icon::Check, self.accent, 15.0)
            } else {
                space().width(15).into()
            };
            let content = row![check, self.face(face, SMALL_ICON, 13.0)]
                .spacing(10)
                .align_y(Alignment::Center);
            self.small_row(content, None, Some(message))
        });
        container(column(rows))
            .padding(iced::padding::bottom(6).left(START - EDGE))
            .into()
    }

    /// Something to type in, in line with the rows
    pub fn typed_row<'a, M: 'a>(self, field: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(field)
            .padding(iced::padding::vertical(4).left(START).right(EDGE))
            .into()
    }

    /// Which apps open a file, next to each other
    pub fn opens_with<'a, M: Clone + 'a>(
        self,
        words: String,
        apps: impl IntoIterator<Item = (Face<'a>, bool, M)>,
    ) -> Element<'a, M> {
        let words = container(self.words(words, 13.0, self.text)).center_y(28);
        let chips = apps.into_iter().map(|(face, on, message)| {
            let color = if on { self.track } else { self.off };
            let content = row![
                self.app_icon(face.icon, 18.0),
                Short::new(face.name, MEDIUM, self.font, self.text)
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            button(container(content).center_y(Length::Fill))
                .on_press(message)
                .padding(iced::padding::left(6).right(12))
                .height(28)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(match status {
                        button::Status::Active => color.into(),
                        _ => between(color, self.text, 0.08).into(),
                    }),
                    border: border::rounded(14.0_f32.min(self.round)),
                    ..button::Style::default()
                })
                .into()
        });
        let all = row![words].extend(chips).spacing(6).wrap();
        container(all.vertical_spacing(6))
            .padding(iced::padding::vertical(6).left(START).right(EDGE))
            .into()
    }

    /// An app with something to take it away
    pub fn app_to_remove<'a, M: Clone + 'a>(self, face: Face<'a>, remove: M) -> Element<'a, M> {
        let content = row![
            container(self.face(face, ICON, TEXT)).width(Length::Fill),
            self.round_button(Icon::Bin, 28.0, Tint::Quiet, remove)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        container(content)
            .center_y(self.row)
            .padding(iced::padding::left(START).right(4))
            .into()
    }

    /// Apps to add, with a field to search them
    pub fn new_apps<'a, M: Clone + 'a>(
        self,
        field: impl Into<Element<'a, M>>,
        apps: Vec<(Face<'a>, M)>,
    ) -> Element<'a, M> {
        const HEIGHT: f32 = 224.0;
        let list: Element<'a, M> = if apps.is_empty() {
            container(self.words(crate::fl!("common-shelf-no-apps"), MEDIUM, self.quiet))
                .padding([6.0, EDGE])
                .into()
        } else {
            let height = HEIGHT.min(32.0 * apps.len() as f32);
            let rows = apps.into_iter().map(|(face, add)| {
                let end = self.words(crate::fl!("common-add"), SMALL, self.accent);
                self.small_row(self.face(face, SMALL_ICON, 13.0), Some(end), Some(add))
            });
            // The bar runs in the margin
            let rows = container(column(rows)).padding(iced::padding::right(8));
            container(self.scroll_with_bar(rows)).height(height).into()
        };
        let field = container(field).padding(iced::padding::left(EDGE));
        container(column![field, list].spacing(4))
            .padding(
                iced::padding::vertical(4)
                    .bottom(10)
                    .left(START - EDGE)
                    .right(EDGE),
            )
            .into()
    }

    pub fn app<'a, M: Clone + 'a>(self, app: AppRow<'a, M>) -> Element<'a, M> {
        let end = row![
            self.words(app.value, MEDIUM, self.quiet),
            self.arrow(Icon::ChevronDown, 14.0, app.open * std::f32::consts::PI)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(self.face(app.face, ICON, TEXT), end, self.row, app.press)
    }

    /// What there is to know and to set about an app, under its row
    pub fn about_app<'a, M: Clone + 'a>(
        self,
        opens: String,
        switches: impl IntoIterator<Item = (std::borrow::Cow<'a, str>, bool, M)>,
        foot: String,
        remove: Option<M>,
    ) -> Element<'a, M> {
        let inside = iced::padding::horizontal(EDGE);
        let opens = container(self.explain(opens)).padding(inside.top(2).bottom(4));
        let switches = switches.into_iter().map(|(name, on, message)| {
            let name = self.words(name, 13.0, self.text);
            self.small_row(name, Some(self.switch(on)), Some(message))
        });
        let remove =
            remove.map(|remove| self.danger_button(crate::fl!("common-shelf-remove-app"), remove));
        let foot = row![container(self.explain(foot)).width(Length::Fill)]
            .push(remove)
            .align_y(Alignment::Center)
            .height(34);
        // The words of the button end where the switches do
        let foot = container(foot).padding(iced::padding::left(EDGE));
        container(column![opens].extend(switches).push(foot).spacing(2))
            .padding(iced::padding::bottom(8).left(START + NAME - EDGE))
            .into()
    }

    /// Something under an app's row, in line with its name
    pub fn under_name<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(content).padding(iced::padding::left(NAME)).into()
    }

    /// A question under a row, with a way out and a way on
    pub fn ask<'a, M: Clone + 'a>(
        self,
        question: String,
        words: impl iced::widget::text::IntoFragment<'a>,
        [(no, cancel), (yes, go)]: [(std::borrow::Cow<'a, str>, M); 2],
    ) -> Element<'a, M> {
        let answers = self.answers(vec![
            self.pill(no, crate::widgets::page::Pill::Plain, Some(cancel)),
            self.pill(yes, crate::widgets::page::Pill::Danger, Some(go)),
        ]);
        let asked = column![self.question(question), self.explain(words), answers].spacing(6);
        self.under(asked)
    }

    /// One of several choices, with what it means under its name
    pub fn pick_told<'a, M: Clone + 'a>(
        self,
        name: impl iced::widget::text::IntoFragment<'a>,
        note: impl iced::widget::text::IntoFragment<'a>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let check: Element<'a, M> = if on {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        };
        let words = column![
            text(name).size(TEXT).font(self.font).color(self.text),
            text(note).size(SMALL).font(self.font).color(self.quiet)
        ]
        .spacing(2);
        let content = row![check, words].spacing(10).align_y(Alignment::Center);
        self.press(content, message)
            .padding([6.5, EDGE])
            .width(Length::Fill)
            .into()
    }

    /// Words as if they were a picture that was made larger
    fn soft<'a, M: 'a>(
        self,
        words: String,
        [size, line]: [f32; 2],
        font: Font,
        ink: Color,
        soft: f32,
    ) -> Element<'a, M> {
        let word = |alpha: f32| {
            let word = text(words.clone())
                .size(size)
                .font(font)
                .wrapping(Wrapping::None);
            let word = word.color(ink.scale_alpha(alpha));
            container(word).height(line)
        };
        // Copies all around it
        let far = 1.0 * soft;
        let around = [
            [0.0, 1.0],
            [2.0, 1.0],
            [1.0, 0.0],
            [1.0, 2.0],
            [0.3, 0.3],
            [1.7, 0.3],
            [0.3, 1.7],
            [1.7, 1.7],
        ];
        let mut all = stack![at([1.0, 1.0], word(mix(1.0, 0.16, soft)))];
        if soft > 0.0 {
            all = all.extend(around.map(|[x, y]| {
                let place = [1.0 + (x - 1.0) * far, 1.0 + (y - 1.0) * far];
                at(place, word(0.15 * soft))
            }));
        }
        all.into()
    }

    /// A Wayland app, an X11 app and an X11 game next to each other
    pub fn x11_looks<'a, M: 'a>(
        self,
        looks: Looks,
        caption: impl iced::widget::text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        let small = if self.is_narrow { 0.55 } else { 1.0 };
        let game = if self.is_narrow {
            crate::fl!("common-shelf-x11-game")
        } else {
            crate::fl!("common-shelf-x11-game-fullscreen")
        };
        let window = |[width, height]: [f32; 2], soft: f32, bars: f32, name: String| {
            let (width, height) = (width * small, height * small);
            // The game doesn't reach the edges then, and what it leaves free is black
            let fill = mix(1.0, 0.74, bars);
            let line = |words: String, size, height, font, ink| {
                self.soft(words, [size * small, height * small], font, ink, soft)
            };
            let words = column![
                line(
                    crate::fl!("common-shelf-settings-saved"),
                    11.0,
                    17.0,
                    self.strong(),
                    self.text
                ),
                line(
                    crate::fl!("common-shelf-sample-sentence"),
                    9.5,
                    15.0,
                    self.font,
                    self.quiet
                ),
            ];
            let filled = |color: Color| {
                move |_: &Theme| {
                    container::Style::default()
                        .background(color)
                        .border(border::rounded(7))
                }
            };
            let inside = container(words)
                .padding([0.0, 9.0 * small])
                .center_y(height * fill)
                .width(width * fill)
                .clip(true)
                .style(filled(self.off));
            let inside = container(inside).style(filled(self.surface.scale_alpha(bars)));
            let black = Color::BLACK.scale_alpha(bars);
            let screen = container(inside)
                .center(Length::Fill)
                .width(width)
                .height(height)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(black)
                        .border(border::rounded(8).color(self.line).width(1))
                });
            let name = self.words(name, 11.0, self.quiet);
            column![container(screen).center_y(80.0 * small), name]
                .spacing(6)
                .align_x(Alignment::Center)
        };
        let soft = looks.compatible;
        let app = [mix(128.0, 146.0, looks.games), mix(66.0, 78.0, looks.games)];
        let windows = row![
            window(
                [128.0, 66.0],
                0.0,
                0.0,
                crate::fl!("common-shelf-wayland-app")
            ),
            window(app, soft, 0.0, crate::fl!("common-shelf-x11-app")),
            window([146.0, 80.0], soft, looks.apps, game),
        ]
        .spacing(16.0 * small)
        .align_y(Alignment::Center);
        self.drawn(windows, caption, self.quiet)
    }

    /// A picture in the middle of a group, and what it shows
    fn drawn<'a, M: 'a>(
        self,
        picture: impl Into<Element<'a, M>>,
        caption: impl iced::widget::text::IntoFragment<'a>,
        ink: Color,
    ) -> Element<'a, M> {
        let caption = text(caption).size(SMALL).font(self.font).color(ink);
        let caption = caption.center().width(Length::Fill);
        let picture = container(picture).center_x(Length::Fill);
        container(column![picture, caption].spacing(8))
            .padding(iced::padding::vertical(4).left(START).right(EDGE).bottom(8))
            .into()
    }

    /// Keys that light up if X11 apps hear them
    pub fn x11_hears<'a, M: 'a>(
        self,
        heard: Heard,
        caption: impl iced::widget::text::IntoFragment<'a>,
        is_warning: bool,
    ) -> Element<'a, M> {
        let small = if self.is_narrow { 0.55 } else { 1.0 };
        let key = |words: String, width: f32, on: f32, ring: f32| {
            let cell_width = width * small;
            let base = if words.len() > 1 { 10.5 } else { 12.0 } * mix(0.55, 1.0, small);
            let measured = self.width(&words, base);
            let room = (cell_width - 4.0).max(1.0);
            let size = if measured > room {
                (base * room / measured).max(5.5)
            } else {
                base
            };
            let ink = between(self.quiet, self.accent, on);
            container(self.words(words, size, ink))
                .center_x(cell_width)
                .center_y(25)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(between(self.off, self.track, on))
                        .border(
                            border::rounded(5)
                                .color(self.accent.scale_alpha(ring))
                                .width(1),
                        )
                })
                .into()
        };
        let modifiers = [
            crate::fl!("common-key-ctrl"),
            crate::fl!("common-key-super"),
            crate::fl!("common-key-alt"),
            crate::fl!("common-key-shift"),
        ]
        .map(|name| key(name, 40.0, heard.modifiers, 0.0));
        let letters = ["p", "a", "s", "s", "w", "o", "r", "d"]
            .map(|letter| key(letter.to_owned(), 23.0, heard.letters, heard.together));
        let gap = 3.0 * small;
        let keys = row![
            row(modifiers).spacing(gap),
            row(letters).spacing(gap),
            key(crate::fl!("common-shelf-mouse"), 50.0, heard.mouse, 0.0)
        ]
        .spacing(13.0 * small);
        let ink = if is_warning { self.amber() } else { self.quiet };
        self.drawn(keys, caption, ink)
    }
}
