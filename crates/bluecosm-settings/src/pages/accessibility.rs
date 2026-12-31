//! The Accessibility page. It has the settings that only need saving. COSMIC Settings has those
//! that change the picture on the screen or need another service.

use std::env;

use bluecosm_core::config::{
    MAGNIFIER, MONO_SOUND, Magnifier, POINTER_SIZE, SCREEN_KEYBOARD_ALWAYS,
    SCREEN_KEYBOARD_GAMEPAD, SCREEN_KEYBOARD_TEXT, SHAKE_TO_FIND, Setting, ViewMoves,
};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::widgets::page::Group;
use iced::Element;

use crate::{Found, Page};

/// The sizes of the pointer in pixels, with how big each is drawn
const POINTERS: [(u32, f32); 5] = [(24, 12.0), (32, 15.0), (48, 18.0), (64, 22.0), (96, 27.0)];
const INCREMENTS: [(u32, &str); 5] = [
    (25, "25%"),
    (50, "50%"),
    (100, "100%"),
    (150, "150%"),
    (200, "200%"),
];
const VIEW_MOVES: [(ViewMoves, &str); 3] = [
    (ViewMoves::Continuously, "Continuously with pointer"),
    (ViewMoves::OnEdge, "When pointer reaches edge"),
    (ViewMoves::Centered, "To keep pointer centered"),
];

const SHAKE: &str = "Shake pointer to find it";
const SHAKE_NOTE: &str = "Quickly shake the mouse to temporarily enlarge the pointer";
const SIZE: &str = "Pointer size";
const MONO: &str = "Play stereo audio as mono";
const SCROLL: &str = "Zoom with Super + scroll";
const OVERLAY: &str = "Show the magnifier overlay";
const INCREMENT: &str = "Zoom increment";
const SIGN_IN: &str = "Start magnifier on sign in";
const VIEW: &str = "Zoomed view moves";
const ALWAYS: &str = "Always show the on-screen keyboard";
const TEXT_FIELD: &str = "Show it when you select a text field";
const GAMEPAD: &str = "Show it with a gamepad";
const GAMEPAD_NOTE: &str = "Press Start and Select/Back at the same time";
const MORE: &str = "Screen reader, contrast and colors";

/// What the search looks through
pub const SETTINGS: [Found; 13] = [
    Found(Page::Accessibility, "Magnifier"),
    Found(Page::Accessibility, SHAKE),
    Found(Page::Accessibility, SIZE),
    Found(Page::Accessibility, MONO),
    Found(Page::Accessibility, "On-screen keyboard"),
    Found(Page::Magnifier, SCROLL),
    Found(Page::Magnifier, OVERLAY),
    Found(Page::Magnifier, INCREMENT),
    Found(Page::Magnifier, SIGN_IN),
    Found(Page::Magnifier, VIEW),
    Found(Page::ScreenKeyboard, ALWAYS),
    Found(Page::ScreenKeyboard, TEXT_FIELD),
    Found(Page::ScreenKeyboard, GAMEPAD),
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
        let usual_size = || env::var("XCURSOR_SIZE").ok()?.parse().ok();
        Self {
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
        *self = Self::read();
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
                title: Some("Vision".into()),
                rows: vec![
                    kit.inner_page("Magnifier", "", crate::Message::Go(Page::Magnifier)),
                    kit.toggle(
                        SHAKE,
                        Some(SHAKE_NOTE.into()),
                        self.shake,
                        Message::Shake(!self.shake).into(),
                    ),
                    kit.pointers(SIZE, pointers),
                ],
            },
            Group {
                title: Some("Hearing".into()),
                rows: vec![kit.toggle(MONO, None, self.mono, Message::Mono(!self.mono).into())],
            },
            Group {
                title: Some("Mobility".into()),
                rows: vec![kit.inner_page(
                    "On-screen keyboard",
                    "",
                    crate::Message::Go(Page::ScreenKeyboard),
                )],
            },
            Group {
                title: None,
                rows: vec![kit.elsewhere(MORE, crate::Message::Cosmic("accessibility"))],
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
        let increments = INCREMENTS.into_iter().map(|(increment, name)| {
            let choose = Message::Magnifier(Magnifier { increment, ..now }).into();
            (name, increment == now.increment, choose)
        });
        let views = VIEW_MOVES.into_iter().map(|(view_moves, name)| {
            let choose = Message::Magnifier(Magnifier { view_moves, ..now }).into();
            kit.pick(name, view_moves == now.view_moves, choose)
        });
        kit.groups([
            Group {
                title: None,
                rows: vec![
                    kit.toggle(
                        SCROLL,
                        Some("With a mouse or touchpad".into()),
                        now.enable_mouse_zoom_shortcuts,
                        change(|zoom| {
                            zoom.enable_mouse_zoom_shortcuts = !zoom.enable_mouse_zoom_shortcuts;
                        }),
                    ),
                    kit.toggle(
                        OVERLAY,
                        None,
                        now.show_overlay,
                        change(|zoom| zoom.show_overlay = !zoom.show_overlay),
                    ),
                    kit.steps(INCREMENT, "Default is 50%", increments),
                    kit.toggle(
                        SIGN_IN,
                        None,
                        now.start_on_login,
                        change(|zoom| zoom.start_on_login = !zoom.start_on_login),
                    ),
                ],
            },
            Group {
                title: Some(VIEW.into()),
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
                    ALWAYS,
                    None,
                    always,
                    Message::KeyboardAlways(!always).into(),
                ),
                kit.toggle(TEXT_FIELD, None, text, Message::KeyboardText(!text).into()),
                kit.toggle(
                    GAMEPAD,
                    Some(GAMEPAD_NOTE.into()),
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
