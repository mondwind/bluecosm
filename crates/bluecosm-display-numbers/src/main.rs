//! Shows a large number on each display for a moment, so that you can tell which is which.
//! `bluecosm-display-numbers eDP-1=1 DP-2=2` says which number goes where.

use std::{
    collections::HashMap,
    env,
    time::{Duration, Instant},
};

use bluecosm_core::config::DARK_MODE;
use bluecosm_core::single;
use bluecosm_ui::kit::{self, Colors, GlassTarget};
use bluecosm_ui::motion::Motion;
use bluecosm_ui::themes;
use iced::{Color, Element, Subscription, Task, Theme, window};
use iced_exwlshell::{
    daemon,
    reexport::{
        Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings, OutputOption,
    },
    settings::{ExWlSettings, LayerShellSettings, StartMode},
    to_layer_message,
};

const NAME: &str = "bluecosm-display-numbers";
const SIDE: u32 = 240;
const STAYS: Duration = Duration::from_secs(2);

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Fade,
    Close,
}

struct Numbers {
    kit: Colors,
    numbers: HashMap<window::Id, String>,
    shown: Motion,
    now: Instant,
}

fn main() -> Result<(), iced_exwlshell::Error> {
    // A second start closes the first one, and takes over
    single::close_running(NAME);
    daemon(
        Numbers::new,
        || NAME.to_owned(),
        Numbers::update,
        Numbers::view,
    )
    .subscription(|numbers: &Numbers| {
        if numbers.shown.is_moving(numbers.now) {
            window::frames().map(Message::Frame)
        } else {
            Subscription::none()
        }
    })
    .style(|_, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::BLACK,
    })
    .default_font(kit::FONT)
    .wl_settings(ExWlSettings {
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..LayerShellSettings::default()
        },
        ..ExWlSettings::default()
    })
    .run()
}

impl Numbers {
    fn new() -> (Self, Task<Message>) {
        let now = Instant::now();
        let mut shown = Motion::new(0.0, 200);
        shown.go(1.0, now);
        let mut numbers = Self {
            kit: themes::look(DARK_MODE.read()).for_glass(GlassTarget::System),
            numbers: HashMap::new(),
            shown,
            now,
        };
        let mut tasks = vec![
            Task::perform(tokio::time::sleep(STAYS), |()| Message::Fade),
            Task::future(async {
                if let Err(why) = single::asked_to_close(NAME).await {
                    eprintln!("Starting this again won't close the numbers: {why}");
                    // They go by themselves
                    std::future::pending::<()>().await;
                }
                Message::Close
            }),
        ];
        for argument in env::args().skip(1) {
            let Some((display, number)) = argument.split_once('=') else {
                continue;
            };
            let (window, open) = Message::layershell_open(NewLayerShellSettings {
                size: LayerSize::px(SIDE, SIDE),
                layer: Layer::Overlay,
                // In the middle, since it holds on to no edge
                anchor: Anchor::empty(),
                exclusive_zone: Some(-1),
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::OutputName(display.to_owned()),
                events_transparent: true,
                namespace: Some(NAME.to_owned()),
                ..NewLayerShellSettings::default()
            });
            numbers.numbers.insert(window, number.to_owned());
            tasks.push(open);
        }
        (numbers, Task::batch(tasks))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Frame(now) => self.now = now,
            Message::Fade => {
                self.now = Instant::now();
                self.shown.go(0.0, self.now);
                let faded = tokio::time::sleep(Duration::from_millis(220));
                return Task::perform(faded, |()| Message::Close);
            }
            Message::Close => return iced::exit(),
            _ => {}
        }
        Task::none()
    }

    fn view(&self, window: window::Id) -> Element<'_, Message> {
        let number = self.numbers.get(&window).map_or("", String::as_str);
        self.kit.large_number(number, self.shown.at(self.now))
    }
}
