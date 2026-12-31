//! The controls of the Users page: faces, the login screen in miniature, and passwords.

use iced::{
    Alignment, Color, ContentFit, Element, Length, Theme, border,
    widget::{Row, button, column, container, image, row, space, text},
};

use crate::kit::{Colors, Icon};
use crate::motion::mix;
use crate::services::accounts::{Account, COLORS, letter, strength};
use crate::widgets::charge::LOW;
use crate::widgets::dots::Progress;
use crate::widgets::page::{EDGE, MEDIUM, Pill, SMALL, START, TEXT};
use crate::widgets::short::Short;
use crate::widgets::switch::between;
use bluecosm_core::attempt::Line;

/// The picture in front of a name
const FACE: f32 = 30.0;
/// The words in front of a field
const NAME: f32 = 112.0;
const SCENE: f32 = 134.0;

/// Someone on the login screen, and how far their row is open
pub struct Person<'a, M> {
    pub account: &'a Account,
    pub open: f32,
    pub press: M,
}

/// Something about an account to type in
pub struct Entry<'a, M> {
    pub name: std::borrow::Cow<'a, str>,
    pub words: &'a str,
    /// None if it can't be changed
    pub change: Option<fn(String) -> M>,
    /// Saves it, once it is something else than before
    pub save: Option<M>,
    pub note: Option<std::borrow::Cow<'a, str>>,
    /// Whether the note says what is wrong
    pub is_wrong: bool,
}

/// A new password, typed twice
pub struct Password<'a, M> {
    pub words: &'a str,
    pub again: &'a str,
    pub is_visible: bool,
    pub change: fn(String) -> M,
    pub change_again: fn(String) -> M,
    pub look: M,
    pub submit: Option<M>,
}

/// The question before an account goes
pub struct Removal<'a, M> {
    pub name: &'a str,
    pub keeps_files: bool,
    pub keep_files: fn(bool) -> M,
    pub cancel: M,
    pub remove: M,
}

impl<M> Password<'_, M> {
    fn differs(&self) -> bool {
        !self.words.is_empty() && !self.again.is_empty() && self.words != self.again
    }
}

impl Colors {
    /// The picture of an account, or a letter on a colour
    pub fn portrait<'a, M: 'a>(self, account: &Account, size: f32) -> Element<'a, M> {
        // A letter is sharper as words than as a picture
        if let Some(picture) = &account.picture
            && picture.color.is_none()
        {
            return image(picture.handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .border_radius(size / 2.0)
                .into();
        }
        let letter = text(letter(account.name()))
            .size(size * 0.46)
            .font(self.strong())
            .color(Color::WHITE);
        let color = COLORS[account.color()];
        container(letter)
            .center(size)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(color)
                    .border(border::rounded(size / 2.0))
            })
            .into()
    }

    /// The login screen in miniature, where a click on someone opens their row
    pub fn login_screen<'a, M: Clone + 'a>(
        self,
        people: impl IntoIterator<Item = Person<'a, M>>,
        caption: String,
        width: f32,
    ) -> Element<'a, M> {
        const TILE: f32 = 94.0;
        let people = people.into_iter().map(|person| {
            let face = self.portrait(person.account, mix(36.0, 44.0, person.open));
            let name = self.fit(person.account.name(), 11.5, TILE - 16.0);
            let content = column![face, self.words(name, 11.5, self.text)]
                .spacing(6)
                .align_x(Alignment::Center);
            let chosen = self.tint.scale_alpha(person.open);
            button(container(content).center(Length::Fill))
                .on_press(person.press)
                .padding(0)
                .width(Length::Fill)
                .height(80)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(match status {
                        button::Status::Active => chosen.into(),
                        _ => between(self.hover, self.tint, person.open).into(),
                    }),
                    border: border::rounded(self.radius),
                    ..button::Style::default()
                })
                .into()
        });
        let people: Vec<Element<'a, M>> = people.collect();
        let room = TILE * people.len() as f32;
        let people = container(row(people)).max_width(room);
        let screen = container(people)
            .center_x(Length::Fill)
            .center_y(104)
            .padding([0, 8])
            .max_width(400)
            .style(move |_: &Theme| container::Style {
                border: border::rounded(self.radius + 4.0).color(self.line).width(1),
                ..container::Style::default()
            });
        let picture = column![screen, self.words(caption, SMALL, self.quiet)]
            .spacing(8)
            .align_x(Alignment::Center);
        self.above((picture, SCENE), width)
    }

    /// The row of an account, which opens what there is to change about it
    pub fn person<'a, M: Clone + 'a>(
        self,
        person: Person<'a, M>,
        value: impl iced::widget::text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        let account = person.account;
        let kind = if account.is_admin {
            crate::fl!("common-people-admin")
        } else {
            crate::fl!("common-people-standard")
        };
        let words = column![
            Short::new(account.name(), TEXT, self.font, self.text),
            self.words(kind, SMALL, self.quiet)
        ]
        .spacing(1);
        let content = row![self.portrait(account, FACE), words]
            .spacing(10)
            .align_y(Alignment::Center);
        let turn = person.open * std::f32::consts::PI;
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.arrow(Icon::ChevronDown, 14.0, turn)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(content, end, self.row.max(52.0), person.press)
    }

    /// The row that opens the ways to change a picture
    pub fn picture_row<'a, M: Clone + 'a>(self, account: &Account, press: M) -> Element<'a, M> {
        let end = row![
            self.words(crate::fl!("common-change"), MEDIUM, self.quiet),
            self.portrait(account, 26.0)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        self.page_row(
            self.words(crate::fl!("common-people-picture"), TEXT, self.text),
            end,
            self.row,
            press,
        )
    }

    pub fn entry_row<'a, M: Clone + 'a>(self, typed: Entry<'a, M>) -> Element<'a, M> {
        let field = self.field(&typed.name, typed.words);
        let field = match typed.change {
            Some(change) => field.on_change(change),
            None => field,
        };
        let field = match &typed.save {
            Some(save) => field.on_submit(save.clone()),
            None => field,
        };
        let save = typed
            .save
            .map(|save| self.pill(crate::fl!("common-save"), Pill::Main, Some(save)));
        let line = row![field].push(save);
        let line = self.line_row(None, (typed.name, NAME), line, self.row);
        let left = if self.is_narrow {
            START
        } else {
            START + NAME + 10.0
        };
        let note = typed.note.map(|note| {
            let ink = if typed.is_wrong { LOW } else { self.quiet };
            let note = text(note).size(SMALL).font(self.font).color(ink);
            container(note).padding(iced::padding::left(left).right(EDGE).bottom(6))
        });
        column![line].push(note).into()
    }

    /// A row with a button at its end
    pub fn button_row<'a, M: Clone + 'a>(
        self,
        name: impl iced::widget::text::IntoFragment<'a>,
        words: impl iced::widget::text::IntoFragment<'a>,
        press: M,
    ) -> Element<'a, M> {
        let press = button(container(self.words(words, MEDIUM, self.text)).center_y(Length::Fill))
            .on_press(press)
            .padding([0, 12])
            .height(28)
            .style(move |_: &Theme, status| button::Style {
                background: Some(match status {
                    button::Status::Active => self.off.into(),
                    _ => between(self.off, self.text, 0.08).into(),
                }),
                border: border::rounded(self.round.min(14.0)),
                ..button::Style::default()
            });
        let name = container(self.words(name, TEXT, self.text)).width(Length::Fill);
        container(row![name, press].align_y(Alignment::Center))
            .center_y(self.row)
            .padding(iced::padding::left(START).right(EDGE))
            .into()
    }

    /// The fields for a new password, how hard it is to guess, and what is wrong with it
    pub fn new_password<'a, M: Clone + 'a>(
        self,
        password: Password<'a, M>,
        id: &'static str,
    ) -> Element<'a, M> {
        let wrong = password
            .differs()
            .then(|| crate::fl!("common-people-password-mismatch"));
        let good = strength(password.words);
        let word = match good {
            1 => crate::fl!("common-people-pw-weak"),
            2 => crate::fl!("common-people-pw-fair"),
            3 => crate::fl!("common-people-pw-good"),
            4.. => crate::fl!("common-people-pw-strong"),
            _ => String::new(),
        };
        let line = Progress {
            line: Line {
                filled: f32::from(good) / 4.0,
                shown: 1.0,
                failed: false,
            },
            full: if good < 3 { LOW } else { self.accent },
            empty: self.off,
            high: None,
        };
        let line: Row<'a, M> = row![
            Element::from(line),
            container(self.words(word, SMALL, self.quiet)).align_right(48)
        ];
        let field = |hint: &str, words, change: fn(String) -> M| {
            let field = self.field(hint, words).on_change(change);
            match &password.submit {
                Some(submit) => field.on_submit(submit.clone()),
                None => field,
            }
        };
        let look = password.look.clone();
        let pw_hint = crate::fl!("common-people-password");
        let confirm_hint = crate::fl!("common-people-confirm-password");
        let first = field(&pw_hint, password.words, password.change).id(id);
        let again = field(&confirm_hint, password.again, password.change_again);
        let wrong = wrong.map(|wrong| self.wrong(wrong));
        column![
            first.secret(password.is_visible, look.clone()),
            again.secret(password.is_visible, look),
            line.spacing(10).height(18).align_y(Alignment::Center),
        ]
        .push(wrong)
        .spacing(6)
        .into()
    }

    /// Something that is wrong with what is typed so far
    pub fn wrong<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words).size(SMALL).font(self.font).color(LOW).into()
    }

    /// What opens under a field, in line with it
    pub fn under_field<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let left = if self.is_narrow { 0.0 } else { NAME + 10.0 };
        self.under(container(content).padding(iced::padding::left(left)))
    }

    pub fn remove_person<'a, M: Clone + 'a>(self, removal: Removal<'a, M>) -> Element<'a, M> {
        let keeps = removal.keeps_files;
        let what = if keeps {
            crate::fl!("common-people-remove-keep-note")
        } else {
            crate::fl!("common-people-remove-delete-note")
        };
        let files = self.short_choices([
            (
                crate::fl!("common-people-keep-files"),
                keeps,
                (removal.keep_files)(true),
            ),
            (
                crate::fl!("common-people-delete-files"),
                !keeps,
                (removal.keep_files)(false),
            ),
        ]);
        let answers = row![
            self.pill(
                crate::fl!("common-cancel"),
                Pill::Plain,
                Some(removal.cancel)
            ),
            self.pill(
                crate::fl!("common-remove"),
                Pill::Danger,
                Some(removal.remove)
            )
        ]
        .spacing(8);
        let end: Element<'a, M> = if self.is_narrow {
            let answers = container(answers).align_right(Length::Fill);
            column![files, answers].spacing(8).into()
        } else {
            row![files, space().width(Length::Fill), answers]
                .align_y(Alignment::Center)
                .into()
        };
        let question = self.question(crate::fl!(
            "common-people-remove-title",
            name = removal.name
        ));
        self.under(column![question, self.explain(what), end].spacing(8))
    }

    /// The quiet way to something that takes away, at the end of a row's settings
    pub fn danger_row<'a, M: Clone + 'a>(
        self,
        words: impl iced::widget::text::IntoFragment<'a>,
        press: M,
    ) -> Element<'a, M> {
        container(self.danger_button(words, press))
            .align_right(Length::Fill)
            .padding(iced::padding::top(4))
            .into()
    }

    /// Why something isn't there, at the end of a row's settings
    pub fn end_note<'a, M: 'a>(
        self,
        words: impl iced::widget::text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        let words = text(words).size(SMALL).font(self.font).color(self.quiet);
        container(words)
            .align_right(Length::Fill)
            .padding(iced::padding::top(6).left(START).right(EDGE).bottom(6))
            .into()
    }
}
