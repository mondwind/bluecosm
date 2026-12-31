//! The Accessibility page. It has the settings that only need saving. COSMIC Settings has those
//! that change the picture on the screen or need another service.

use std::env;

use bluecosm_core::config::{
    MAGNIFIER, MONO_SOUND, Magnifier, POINTER_SIZE, SCREEN_KEYBOARD_ALWAYS,
    SCREEN_KEYBOARD_GAMEPAD, SCREEN_KEYBOARD_TEXT, SHAKE_TO_FIND, Setting, ViewMoves,
};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::widgets::page::Group;
use iced::Element;

use crate::{Page, SearchItem};

/// The sizes of the pointer in pixels, with how big each is drawn
const POINTERS: [(u32, f32); 5] = [(24, 12.0), (32, 15.0), (48, 18.0), (64, 22.0), (96, 27.0)];
const INCREMENTS: [u32; 5] = [25, 50, 100, 150, 200];

fn view_move_label(view_moves: ViewMoves) -> String {
    match view_moves {
        ViewMoves::Continuously => crate::fl!("settings-a11y-zoom-continuous"),
        ViewMoves::OnEdge => crate::fl!("settings-a11y-zoom-edge"),
        ViewMoves::Centered => crate::fl!("settings-a11y-zoom-centered"),
    }
}

/// What the search looks through
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Accessibility,
        en_name: "Magnifier",
        localized: || crate::fl!("settings-a11y-magnifier"),
    },
    SearchItem {
        page: Page::Accessibility,
        en_name: "Shake pointer to find it",
        localized: || crate::fl!("settings-a11y-shake"),
    },
    SearchItem {
        page: Page::Accessibility,
        en_name: "Pointer size",
        localized: || crate::fl!("settings-a11y-pointer-size"),
    },
    SearchItem {
        page: Page::Accessibility,
        en_name: "Play stereo audio as mono",
        localized: || crate::fl!("settings-a11y-mono"),
    },
    SearchItem {
        page: Page::Accessibility,
        en_name: "On-screen keyboard",
        localized: || crate::fl!("settings-a11y-screen-keyboard"),
    },
    SearchItem {
        page: Page::Magnifier,
        en_name: "Zoom with Super + scroll",
        localized: || crate::fl!("settings-a11y-zoom-scroll"),
    },
    SearchItem {
        page: Page::Magnifier,
        en_name: "Show the magnifier overlay",
        localized: || crate::fl!("settings-a11y-zoom-overlay"),
    },
    SearchItem {
        page: Page::Magnifier,
        en_name: "Zoom increment",
        localized: || crate::fl!("settings-a11y-zoom-increment"),
    },
    SearchItem {
        page: Page::Magnifier,
        en_name: "Start magnifier on sign in",
        localized: || crate::fl!("settings-a11y-zoom-login"),
    },
    SearchItem {
        page: Page::Magnifier,
        en_name: "Zoomed view moves",
        localized: || crate::fl!("settings-a11y-zoom-view"),
    },
    SearchItem {
        page: Page::ScreenKeyboard,
        en_name: "Always show the on-screen keyboard",
        localized: || crate::fl!("settings-a11y-osk-always"),
    },
    SearchItem {
        page: Page::ScreenKeyboard,
        en_name: "Show it when you select a text field",
        localized: || crate::fl!("settings-a11y-osk-text"),
    },
    SearchItem {
        page: Page::ScreenKeyboard,
        en_name: "Show it with a gamepad",
        localized: || crate::fl!("settings-a11y-osk-gamepad"),
    },
];

#[derive(Debug, Clone, Copy)]
pub enum Message {
    Shake(bool),
    PointerSize(u32),
    Mono(bool),
    Magnifier(Magnifier),
    KeyboardAlways(bool),
    KeyboardText(bool),
    KeyboardGamepad(bool),
}

pub struct State {
    formats: Formats,
    shake: bool,
    pointer_size: u32,
    mono: bool,
    magnifier: Magnifier,
    keyboard_always: bool,
    keyboard_text: bool,
    keyboard_gamepad: bool,
}

impl State {
    pub fn read() -> Self {
        Self::read_with(Formats::of_env())
    }

    fn read_with(formats: Formats) -> Self {
        let usual_size = || env::var("XCURSOR_SIZE").ok()?.parse().ok();
        Self {
            formats,
            shake: SHAKE_TO_FIND.read(),
            pointer_size: POINTER_SIZE.read().or_else(usual_size).unwrap_or(24),
            mono: MONO_SOUND.read(),
            magnifier: MAGNIFIER.read(),
            keyboard_always: SCREEN_KEYBOARD_ALWAYS.read(),
            keyboard_text: SCREEN_KEYBOARD_TEXT.read(),
            keyboard_gamepad: SCREEN_KEYBOARD_GAMEPAD.read(),
        }
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Shake(on) => save(SHAKE_TO_FIND, on),
            Message::PointerSize(size) => save(POINTER_SIZE, Some(size)),
            Message::Mono(on) => save(MONO_SOUND, on),
            Message::Magnifier(magnifier) => save(MAGNIFIER, magnifier),
            Message::KeyboardAlways(on) => save(SCREEN_KEYBOARD_ALWAYS, on),
            Message::KeyboardText(on) => save(SCREEN_KEYBOARD_TEXT, on),
            Message::KeyboardGamepad(on) => save(SCREEN_KEYBOARD_GAMEPAD, on),
        }
        // What is on screen is what got saved
        *self = Self::read_with(self.formats.clone());
    }

    pub fn view(&self, kit: Colors) -> Element<'_, crate::Message> {
        let nearest = POINTERS
            .into_iter()
            .min_by_key(|(size, _)| size.abs_diff(self.pointer_size))
            .map(|(size, _)| size);
        let pointers = POINTERS.into_iter().map(|(size, drawn)| {
            let choose = Message::PointerSize(size).into();
            (drawn, Some(size) == nearest, choose)
        });
        kit.groups([
            Group {
                title: Some(crate::fl!("settings-a11y-vision").into()),
                rows: vec![
                    kit.inner_page(
                        crate::fl!("settings-a11y-magnifier"),
                        "",
                        crate::Message::Go(Page::Magnifier),
                    ),
                    kit.toggle(
                        crate::fl!("settings-a11y-shake"),
                        Some(crate::fl!("settings-a11y-shake-note").into()),
                        self.shake,
                        Message::Shake(!self.shake).into(),
                    ),
                    kit.pointers(crate::fl!("settings-a11y-pointer-size"), pointers),
                ],
            },
            Group {
                title: Some(crate::fl!("settings-a11y-hearing").into()),
                rows: vec![kit.toggle(
                    crate::fl!("settings-a11y-mono"),
                    None,
                    self.mono,
                    Message::Mono(!self.mono).into(),
                )],
            },
            Group {
                title: Some(crate::fl!("settings-a11y-mobility").into()),
                rows: vec![kit.inner_page(
                    crate::fl!("settings-a11y-screen-keyboard"),
                    "",
                    crate::Message::Go(Page::ScreenKeyboard),
                )],
            },
            Group {
                title: None,
                rows: vec![kit.elsewhere(
                    crate::fl!("settings-a11y-more"),
                    crate::Message::Cosmic("accessibility"),
                )],
            },
        ])
    }

    pub fn magnifier(&self, kit: Colors) -> Element<'_, crate::Message> {
        let now = self.magnifier;
        let change = |change: fn(&mut Magnifier)| {
            let mut magnifier = now;
            change(&mut magnifier);
            Message::Magnifier(magnifier).into()
        };
        let increments = INCREMENTS.into_iter().map(|increment| {
            let choose = Message::Magnifier(Magnifier { increment, ..now }).into();
            let shown = format!("{}%", self.formats.number(i64::from(increment), 0));
            (shown, increment == now.increment, choose)
        });
        let views = [
            ViewMoves::Continuously,
            ViewMoves::OnEdge,
            ViewMoves::Centered,
        ]
        .into_iter()
        .map(|view_moves| {
            let choose = Message::Magnifier(Magnifier { view_moves, ..now }).into();
            kit.pick(
                view_move_label(view_moves),
                view_moves == now.view_moves,
                choose,
            )
        });
        let default_note = crate::fl!(
            "settings-a11y-zoom-increment-default",
            percent = self.formats.number(50, 0)
        );
        kit.groups([
            Group {
                title: None,
                rows: vec![
                    kit.toggle(
                        crate::fl!("settings-a11y-zoom-scroll"),
                        Some(crate::fl!("settings-a11y-zoom-scroll-note").into()),
                        now.enable_mouse_zoom_shortcuts,
                        change(|zoom| {
                            zoom.enable_mouse_zoom_shortcuts = !zoom.enable_mouse_zoom_shortcuts;
                        }),
                    ),
                    kit.toggle(
                        crate::fl!("settings-a11y-zoom-overlay"),
                        None,
                        now.show_overlay,
                        change(|zoom| zoom.show_overlay = !zoom.show_overlay),
                    ),
                    kit.steps(
                        crate::fl!("settings-a11y-zoom-increment"),
                        default_note,
                        increments,
                    ),
                    kit.toggle(
                        crate::fl!("settings-a11y-zoom-login"),
                        None,
                        now.start_on_login,
                        change(|zoom| zoom.start_on_login = !zoom.start_on_login),
                    ),
                ],
            },
            Group {
                title: Some(crate::fl!("settings-a11y-zoom-view").into()),
                rows: views.collect(),
            },
        ])
    }

    pub fn screen_keyboard(&self, kit: Colors) -> Element<'_, crate::Message> {
        let (always, text) = (self.keyboard_always, self.keyboard_text);
        let gamepad = self.keyboard_gamepad;
        kit.groups([Group {
            title: None,
            rows: vec![
                kit.toggle(
                    crate::fl!("settings-a11y-osk-always"),
                    None,
                    always,
                    Message::KeyboardAlways(!always).into(),
                ),
                kit.toggle(
                    crate::fl!("settings-a11y-osk-text"),
                    None,
                    text,
                    Message::KeyboardText(!text).into(),
                ),
                kit.toggle(
                    crate::fl!("settings-a11y-osk-gamepad"),
                    Some(crate::fl!("settings-a11y-osk-gamepad-note").into()),
                    gamepad,
                    Message::KeyboardGamepad(!gamepad).into(),
                ),
            ],
        }])
    }
}

fn save<T>(setting: Setting<T>, value: T)
where
    T: Copy + std::fmt::Debug + serde::Serialize + serde::de::DeserializeOwned,
{
    if let Err(why) = setting.write(value) {
        eprintln!("{setting:?} wasn't saved: {why}");
    }
}
