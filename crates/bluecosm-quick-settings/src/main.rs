//! The quick menu in the top right corner, where the panel doesn't run.
//!
//! Running it opens the menu. Running it again, pressing Escape or clicking elsewhere closes it.
//! `bluecosm-quick-settings edit` opens it to choose which settings are in it.

use std::env;

use bluecosm_core::single;
use bluecosm_core::watch;
use bluecosm_ui::kit::{self, GlassTarget};
use bluecosm_ui::services::quick_menu::{self, Menu};
use bluecosm_ui::widgets::blur::BlurFrame;
use iced::{
    Color, Element, Length, Subscription, Task, Theme, keyboard,
    widget::{container, mouse_area, opaque},
};
use iced_exwlshell::{
    layershell::application,
    reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize},
    settings::LayerShellSettings,
    to_layer_message,
};

const NAME: &str = "bluecosm-quick-settings";

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Menu(quick_menu::Message),
    Close,
}

fn main() -> Result<(), iced_exwlshell::Error> {
    if single::close_running(NAME) {
        return Ok(());
    }
    bluecosm_ui::i18n::init();
    application(new, || NAME.to_owned(), update, view)
        .subscription(|menu: &Menu| {
            Subscription::batch([
                menu.subscription(&menu.needs()).map(Message::Menu),
                Subscription::run_with(&[watch::Part::Look, watch::Part::Quiet][..], watch::follow)
                    .map(|part| Message::Menu(quick_menu::Message::Setting(part))),
                Subscription::run(close_requests),
                keyboard::listen().filter_map(|event| match event {
                    keyboard::Event::KeyPressed {
                        key: keyboard::Key::Named(keyboard::key::Named::Escape),
                        ..
                    } => Some(Message::Close),
                    _ => None,
                }),
            ])
        })
        .style(|_, _: &Theme| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::BLACK,
        })
        .default_font(kit::FONT)
        .layer_settings(LayerShellSettings {
            // It covers the screen, so that a click anywhere else reaches it and closes it
            size: LayerSize::FILL,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            // Keep clear of the space that panels reserve
            exclusive_zone: 0,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..LayerShellSettings::default()
        })
        .run()
}

fn new() -> (Menu, Task<Message>) {
    let (mut menu, task) = Menu::new();
    let task = if env::args().nth(1).as_deref() == Some("edit") {
        Task::batch([task, menu.update(quick_menu::Message::Edit)])
    } else {
        task
    };
    (menu, task.map(Message::Menu))
}

fn update(menu: &mut Menu, message: Message) -> Task<Message> {
    match message {
        Message::Close | Message::Menu(quick_menu::Message::Close) => iced::exit(),
        Message::Menu(message) => menu.update(message).map(Message::Menu),
        _ => Task::none(),
    }
}

fn view(menu: &Menu) -> Element<'_, Message> {
    let kit = menu.look().for_glass(GlassTarget::Applets);
    let content = menu.view(kit).map(Message::Menu);
    let radius = kit.window_radius();
    let content = BlurFrame::new(
        kit.surface(content, radius).width(quick_menu::width(kit)),
        radius,
        kit.is_glass(),
    );
    mouse_area(
        container(opaque(content))
            .padding(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::Right),
    )
    .on_press(Message::Close)
    .into()
}

/// Closes the menu when it is started a second time.
fn close_requests() -> impl futures::Stream<Item = Message> {
    let asked = futures::stream::once(single::asked_to_close(NAME));
    futures::StreamExt::filter_map(asked, async |asked| match asked {
        Ok(()) => Some(Message::Close),
        Err(why) => {
            eprintln!("Starting this again won't close the menu: {why}");
            None
        }
    })
}
