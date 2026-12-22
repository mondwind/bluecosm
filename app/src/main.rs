// SPDX-License-Identifier: GPL-3.0-only
//! The Bluecosm app: updates, going back to the previous version, optional apps and cleanup.

mod apps;
mod cleanup;
mod system;

use apps::Entry;
use cleanup::Leftovers;
use cosmic::app::{Settings, Task};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, about::About, button, icon, menu, nav_bar, settings, text};
use cosmic::{Application, ApplicationExt, Apply, Element, theme};
use std::collections::HashMap;
use system::{Error, Status, Version};

const ICON: &[u8] = include_bytes!("../data/io.github.mondwind.Bluecosm.svg");

fn main() -> cosmic::iced::Result {
    let settings = Settings::default().size(cosmic::iced::Size::new(820.0, 600.0));
    cosmic::app::run_single_instance::<App>(settings, Flags)
}

/// The app takes no arguments; single-instance apps need a type that says so
#[derive(Debug, Clone)]
struct Flags;

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Updates,
    Rollback,
    Apps,
    Cleanup,
}

/// What the app is waiting for. Only one of these runs at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Busy {
    Loading,
    Checking,
    Updating,
    RollingBack,
    ChangingSetting,
    /// Installing or removing the app with this name
    ChangingApp(&'static str),
    Cleaning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Rollback,
    Restart,
    RemoveApp(Entry),
    CleanUp,
}

#[derive(Debug, Clone)]
enum Message {
    /// Whether an update was already running when the app started, and the status
    Loaded(bool, Result<Status, Error>),
    Check,
    Update,
    Rollback,
    Restart,
    Refreshed(Result<Status, Error>),
    AutomaticUpdates(bool),
    AutomaticUpdatesAre(bool, Option<Error>),
    VirtualMachines(bool),
    VirtualMachinesAre(Option<bool>, Option<Error>),
    Restarted(Result<(), Error>),
    /// Installs the app, or removes it if it is installed
    ChangeApp(Entry),
    /// What went wrong, if anything, and the apps as they are now
    AppChanged(Option<Error>, Result<Vec<Entry>, Error>),
    Apps(Result<Vec<Entry>, Error>),
    CleanUp,
    CleanedUp(Option<Error>, Result<Leftovers, Error>),
    Leftovers(Result<Leftovers, Error>),
    Ask(Dialog),
    CloseDialog,
    CloseError,
    ToggleAbout,
    OpenUrl(String),
}

struct App {
    core: cosmic::Core,
    nav: nav_bar::Model,
    about: About,
    status: Status,
    automatic_updates: bool,
    /// `None` if the image doesn't have them
    virtual_machines: Option<bool>,
    /// Not read yet when `None`, as with the leftovers
    apps: Option<Vec<Entry>>,
    leftovers: Option<Leftovers>,
    busy: Option<Busy>,
    dialog: Option<Dialog>,
    error: Option<String>,
}

impl Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = "io.github.mondwind.Bluecosm";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _flags: Flags) -> (Self, Task<Message>) {
        let mut nav = nav_bar::Model::default();
        nav.insert()
            .text("Updates")
            .icon(icon::from_name("software-update-available-symbolic"))
            .data(Page::Updates)
            .activate();
        nav.insert()
            .text("Rollback")
            .icon(icon::from_name("document-open-recent-symbolic"))
            .data(Page::Rollback);
        nav.insert()
            .text("Apps")
            .icon(icon::from_name("application-x-executable-symbolic"))
            .data(Page::Apps);
        nav.insert()
            .text("Cleanup")
            .icon(icon::from_name("user-trash-symbolic"))
            .data(Page::Cleanup);

        let about = About::default()
            .name("Bluecosm")
            .icon(icon::from_svg_bytes(ICON))
            .version(env!("CARGO_PKG_VERSION"))
            .license(env!("CARGO_PKG_LICENSE"))
            .links([("Source code", env!("CARGO_PKG_REPOSITORY"))]);

        let mut app = App {
            core,
            nav,
            about,
            status: Status::default(),
            automatic_updates: false,
            virtual_machines: None,
            apps: None,
            leftovers: None,
            busy: Some(Busy::Loading),
            dialog: None,
            error: None,
        };
        let tasks = Task::batch([
            app.set_title(),
            cosmic::task::future(async {
                Message::AutomaticUpdatesAre(system::automatic_updates().await, None)
            }),
            cosmic::task::future(async {
                Message::Loaded(system::is_updating().await, system::status().await)
            }),
        ]);
        (app, tasks)
    }

    fn header_start(&self) -> Vec<Element<'_, Message>> {
        let bar = menu::bar(vec![menu::Tree::with_children(
            Element::from(menu::root("View")),
            menu::items(
                &HashMap::new(),
                vec![menu::Item::Button(
                    "About Bluecosm...",
                    None,
                    MenuAction::About,
                )],
            ),
        )]);
        vec![bar.into()]
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Message> {
        self.nav.activate(id);
        // Read again each time, because other programs change these too
        let read = match self.nav.active_data::<Page>() {
            Some(Page::Apps) => Task::batch([
                cosmic::task::future(async { Message::Apps(apps::list().await) }),
                cosmic::task::future(async {
                    Message::VirtualMachinesAre(system::virtual_machines().await, None)
                }),
            ]),
            Some(Page::Cleanup) => {
                self.leftovers = None;
                cosmic::task::future(async { Message::Leftovers(cleanup::find().await) })
            }
            _ => Task::none(),
        };
        Task::batch([self.set_title(), read])
    }

    fn context_drawer(&self) -> widget::ContextDrawer<'_, Message> {
        widget::context_drawer(
            widget::about(&self.about, |url| Message::OpenUrl(url.to_owned())),
            Message::ToggleAbout,
        )
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let (title, body, action, message) = match self.dialog? {
            Dialog::Rollback => {
                let mut body = "The previous version starts at the next restart. \
                    Your files and apps stay as they are."
                    .to_owned();
                if self.status.staged.is_some() {
                    body.push_str(" The update that is ready to install will be dropped.");
                }
                (
                    "Go back to the previous version?",
                    body,
                    "Go back",
                    Message::Rollback,
                )
            }
            Dialog::Restart => (
                "Restart now?",
                "Save your work first. All open apps will close.".to_owned(),
                "Restart",
                Message::Restart,
            ),
            Dialog::RemoveApp(entry) => (
                "Remove this app?",
                format!(
                    "{} goes, but your files and settings for it stay.",
                    entry.app.name
                ),
                "Remove",
                Message::ChangeApp(entry),
            ),
            Dialog::CleanUp => (
                "Remove what isn't used?",
                "Everything on this page is removed. Flatpak downloads a part again \
                 if an app you install later needs it."
                    .to_owned(),
                "Remove",
                Message::CleanUp,
            ),
        };
        Some(
            widget::dialog()
                .title(title)
                .body(body)
                .primary_action(button::suggested(action).on_press(message))
                .secondary_action(button::standard("Cancel").on_press(Message::CloseDialog))
                .into(),
        )
    }

    fn on_escape(&mut self) -> Task<Message> {
        self.dialog = None;
        Task::none()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(updating, result) => {
                self.refreshed(result);
                if updating {
                    return self.start(Busy::Updating, system::update());
                }
                if self.error.is_none() && !self.status.is_local() {
                    return self.start(Busy::Checking, system::check());
                }
            }
            Message::Check => return self.start(Busy::Checking, system::check()),
            Message::Update => return self.start(Busy::Updating, system::update()),
            Message::Rollback => return self.start(Busy::RollingBack, system::rollback()),
            Message::Refreshed(result) => self.refreshed(result),
            Message::AutomaticUpdates(on) => {
                self.busy = Some(Busy::ChangingSetting);
                self.error = None;
                return cosmic::task::future(async move {
                    let (is_on, error) = system::set_automatic_updates(on).await;
                    Message::AutomaticUpdatesAre(is_on, error)
                });
            }
            Message::AutomaticUpdatesAre(on, error) => {
                self.automatic_updates = on;
                if self.busy == Some(Busy::ChangingSetting) {
                    self.busy = None;
                }
                self.show(error);
            }
            Message::VirtualMachines(on) => {
                self.busy = Some(Busy::ChangingSetting);
                self.error = None;
                return cosmic::task::future(async move {
                    let (is_on, error) = system::set_virtual_machines(on).await;
                    Message::VirtualMachinesAre(is_on, error)
                });
            }
            Message::VirtualMachinesAre(on, error) => {
                self.virtual_machines = on;
                if self.busy == Some(Busy::ChangingSetting) {
                    self.busy = None;
                }
                self.show(error);
            }
            Message::Restart => {
                self.dialog = None;
                return cosmic::task::future(async { Message::Restarted(system::restart().await) });
            }
            Message::Restarted(result) => self.show(result.err()),
            Message::ChangeApp(Entry { app, installed }) => {
                self.busy = Some(Busy::ChangingApp(app.name));
                self.dialog = None;
                self.error = None;
                return cosmic::task::future(async move {
                    let result = match installed {
                        Some(scope) => apps::remove(app, scope).await,
                        None => apps::install(app).await,
                    };
                    Message::AppChanged(result.err(), apps::list().await)
                });
            }
            Message::AppChanged(error, result) => {
                self.busy = None;
                self.apps_read(result);
                self.show(error);
            }
            Message::Apps(result) => self.apps_read(result),
            Message::CleanUp => {
                self.dialog = None;
                self.error = None;
                if let Some(leftovers) = self.leftovers.clone() {
                    self.busy = Some(Busy::Cleaning);
                    return cosmic::task::future(async move {
                        let result = cleanup::remove(leftovers).await;
                        Message::CleanedUp(result.err(), cleanup::find().await)
                    });
                }
            }
            Message::CleanedUp(error, result) => {
                self.busy = None;
                self.leftovers_read(result);
                self.show(error);
            }
            Message::Leftovers(result) => self.leftovers_read(result),
            Message::Ask(dialog) => self.dialog = Some(dialog),
            Message::CloseDialog => self.dialog = None,
            Message::CloseError => self.error = None,
            Message::ToggleAbout => self.toggle_show_context(),
            Message::OpenUrl(url) => {
                // Left to the desktop; there is nothing useful to do if it fails
                let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.nav.active_data::<Page>() {
            Some(Page::Rollback) => self.rollback_page(),
            Some(Page::Apps) => self.apps_page(),
            Some(Page::Cleanup) => self.cleanup_page(),
            _ => self.updates_page(),
        };
        let spacing = theme::spacing();
        widget::column::with_capacity(2)
            .push_maybe(
                self.error
                    .as_deref()
                    .map(|error| widget::warning(error).on_close(Message::CloseError)),
            )
            .push(page)
            .spacing(spacing.space_m)
            .width(Length::Fill)
            .max_width(640)
            .apply(widget::container)
            .padding([0, spacing.space_m, spacing.space_m, spacing.space_m])
            .center_x(Length::Fill)
            .apply(widget::scrollable)
            .height(Length::Fill)
            .into()
    }
}

impl App {
    fn set_title(&mut self) -> Task<Message> {
        let page = self.nav.text(self.nav.active()).unwrap_or_default();
        let title = format!("{page} — Bluecosm");
        match self.core.main_window_id() {
            Some(id) => self.set_window_title(title, id),
            None => Task::none(),
        }
    }

    fn start(
        &mut self,
        busy: Busy,
        action: impl Future<Output = Result<Status, Error>> + Send + 'static,
    ) -> Task<Message> {
        self.busy = Some(busy);
        self.dialog = None;
        self.error = None;
        cosmic::task::future(async move { Message::Refreshed(action.await) })
    }

    fn refreshed(&mut self, result: Result<Status, Error>) {
        self.busy = None;
        match result {
            Ok(status) => self.status = status,
            Err(error) => self.show(Some(error)),
        }
    }

    fn apps_read(&mut self, result: Result<Vec<Entry>, Error>) {
        match result {
            Ok(apps) => self.apps = Some(apps),
            Err(error) => self.show(Some(error)),
        }
    }

    fn leftovers_read(&mut self, result: Result<Leftovers, Error>) {
        match result {
            Ok(leftovers) => self.leftovers = Some(leftovers),
            Err(error) => self.show(Some(error)),
        }
    }

    fn show(&mut self, error: Option<Error>) {
        if let Some(Error::Failed(message)) = error {
            self.error = Some(message);
        }
    }

    /// `message`, unless something is running that it would get in the way of
    fn when_idle(&self, message: Message) -> Option<Message> {
        self.busy.is_none().then_some(message)
    }

    fn updates_page(&self) -> Element<'_, Message> {
        let status = &self.status;
        let restart = || button::suggested("Restart").on_press(Message::Ask(Dialog::Restart));
        let update = |suggested: bool| {
            let button = if suggested {
                button::suggested
            } else {
                button::standard
            };
            button("Update now").on_press_maybe(self.when_idle(Message::Update))
        };

        let (title, detail, buttons): (&str, String, Vec<Element<'_, Message>>) = match self.busy {
            Some(Busy::Loading) => ("Reading the system status", String::new(), vec![]),
            Some(Busy::Checking) => ("Looking for updates", String::new(), vec![]),
            Some(Busy::Updating) => (
                "Updating",
                "This can take a while. You can keep working or close this window.".to_owned(),
                vec![],
            ),
            _ => {
                let check =
                    button::standard("Check again").on_press_maybe(self.when_idle(Message::Check));
                if status.rollback_queued {
                    (
                        "The previous version starts at the next restart",
                        "You can undo this on the Rollback page.".to_owned(),
                        vec![restart().into()],
                    )
                } else if let Some(staged) = &status.staged {
                    (
                        "Restart to finish updating",
                        describe("Ready to install", staged),
                        vec![restart().into(), check.into()],
                    )
                } else if let Some(available) = &status.available {
                    (
                        "An update is available",
                        describe("New version", available),
                        vec![update(true).into(), check.into()],
                    )
                } else if status.is_local() {
                    (
                        "This system can't find updates online",
                        "It was installed from an image on a PC, not from the published one. \
                         The dev guide explains how to switch."
                            .to_owned(),
                        vec![],
                    )
                } else if status.booted.is_some() {
                    (
                        "Bluecosm is up to date",
                        "Update now also updates your apps.".to_owned(),
                        vec![update(false).into(), check.into()],
                    )
                } else {
                    (
                        "The system status isn't known",
                        String::new(),
                        vec![check.into()],
                    )
                }
            }
        };

        let spacing = theme::spacing();
        let running = matches!(
            self.busy,
            Some(Busy::Loading | Busy::Checking | Busy::Updating)
        );
        let summary = widget::column::with_capacity(4)
            .push(text::title3(title))
            .push_maybe((!detail.is_empty()).then(|| text::body(detail)))
            .push_maybe(
                running.then(|| widget::progress_bar::indeterminate_linear().width(Length::Fill)),
            )
            .push_maybe((!buttons.is_empty()).then(|| {
                widget::row::with_children(buttons)
                    .spacing(spacing.space_xs)
                    .align_y(Alignment::Center)
            }))
            .spacing(spacing.space_s);

        widget::column::with_capacity(3)
            .push(summary)
            .push(settings::section().add(self.automatic_updates_item(
                "Daily, in the background. A new version starts at the next restart.",
            )))
            .push_maybe(
                status
                    .booted
                    .as_ref()
                    .map(|booted| version_section("This system", booted, true)),
            )
            .spacing(spacing.space_l)
            .into()
    }

    fn rollback_page(&self) -> Element<'_, Message> {
        let status = &self.status;
        let spacing = theme::spacing();

        let action: Element<'_, Message> = match &status.previous {
            _ if self.busy == Some(Busy::Loading) => text::body("Reading the system status").into(),
            None => text::body(
                "There is no previous version yet. The one you are using now becomes the \
                 previous version after the next update.",
            )
            .into(),
            Some(_) if status.rollback_queued => widget::column::with_capacity(2)
                .push(text::body(
                    "The previous version starts at the next restart.",
                ))
                .push(
                    widget::row::with_capacity(2)
                        .push(button::suggested("Restart").on_press(Message::Ask(Dialog::Restart)))
                        .push(
                            button::standard("Undo")
                                .on_press_maybe(self.when_idle(Message::Rollback)),
                        )
                        .spacing(spacing.space_xs),
                )
                .spacing(spacing.space_s)
                .into(),
            Some(_) => widget::column::with_capacity(2)
                .push(text::body(
                    "If an update broke something, go back to the version you used before it. \
                     Your files and apps stay as they are.",
                ))
                .push(
                    button::standard("Go back...")
                        .on_press_maybe(self.when_idle(Message::Ask(Dialog::Rollback))),
                )
                .spacing(spacing.space_s)
                .into(),
        };

        // Only of interest after switching to another image
        let show_image = status
            .previous
            .as_ref()
            .zip(status.booted.as_ref())
            .is_some_and(|(previous, booted)| previous.image != booted.image);

        widget::column::with_capacity(4)
            .push(
                widget::column::with_capacity(2)
                    .push(text::title3("Go back to the previous version"))
                    .push(action)
                    .spacing(spacing.space_s),
            )
            .push_maybe(status.previous.as_ref().map(|_| {
                settings::section().add(self.automatic_updates_item(
                    "Turn this off to stay on the previous version. Otherwise the next \
                     automatic update brings the newer one back.",
                ))
            }))
            .push_maybe(
                status
                    .previous
                    .as_ref()
                    .map(|version| version_section("Previous version", version, show_image)),
            )
            .push_maybe(
                status
                    .booted
                    .as_ref()
                    .map(|version| version_section("Running now", version, show_image)),
            )
            .spacing(spacing.space_l)
            .into()
    }

    fn apps_page(&self) -> Element<'_, Message> {
        let spacing = theme::spacing();
        let list = self.apps.as_ref().map(|apps| {
            apps.iter().fold(settings::section(), |list, entry| {
                list.add(self.app_item(*entry))
            })
        });
        let virtual_machines =
            self.virtual_machines.map(|on| {
                settings::section().title("Virtual machines").add(
                    settings::item::builder("Run virtual machines")
                        .description(
                            "Lets Virtual Machine Manager run other systems in a window. \
                         Nothing of it runs while this is off.",
                        )
                        .control(widget::toggler(on).on_toggle_maybe(
                            self.busy.is_none().then_some(Message::VirtualMachines),
                        )),
                )
            });
        widget::column::with_capacity(3)
            .push(
                widget::column::with_capacity(2)
                    .push(text::title3("Optional apps"))
                    .push(text::body(if list.is_some() {
                        "These come from Flathub and Homebrew, and stay up to date by \
                         themselves. COSMIC Store has many more."
                    } else {
                        "Reading the installed apps"
                    }))
                    .spacing(spacing.space_s),
            )
            .push_maybe(list)
            .push_maybe(virtual_machines)
            .spacing(spacing.space_l)
            .into()
    }

    fn app_item(&self, entry: Entry) -> Element<'_, Message> {
        let control: Element<'_, Message> = if self.busy == Some(Busy::ChangingApp(entry.app.name))
        {
            text::body(if entry.installed.is_some() {
                "Removing"
            } else {
                "Installing"
            })
            .into()
        } else if entry.installed.is_some() {
            button::standard("Remove...")
                .on_press_maybe(self.when_idle(Message::Ask(Dialog::RemoveApp(entry))))
                .into()
        } else {
            button::standard("Install")
                .on_press_maybe(self.when_idle(Message::ChangeApp(entry)))
                .into()
        };
        settings::item::builder(entry.app.name)
            .description(entry.app.description)
            .control(control)
            .into()
    }

    fn cleanup_page(&self) -> Element<'_, Message> {
        let spacing = theme::spacing();
        let found = self
            .leftovers
            .as_ref()
            .filter(|leftovers| !leftovers.is_empty());
        let cleaning = self.busy == Some(Busy::Cleaning);
        let (title, detail) = match (&self.leftovers, found) {
            _ if cleaning => ("Removing".to_owned(), "This can take a minute."),
            (None, _) if self.error.is_none() => (
                "Looking for things nothing uses".to_owned(),
                "This can take a moment.",
            ),
            (None, _) => ("Nothing to show".to_owned(), ""),
            (_, None) => (
                "Nothing to clean up".to_owned(),
                "Everything Flatpak and podman keep is in use.",
            ),
            (_, Some(leftovers)) => (
                format!("Free up to {}", cleanup::size(leftovers.size())),
                "No app or container uses these. Your own files are never touched.",
            ),
        };
        let button = found.filter(|_| !cleaning).map(|_| {
            button::suggested("Remove all...")
                .on_press_maybe(self.when_idle(Message::Ask(Dialog::CleanUp)))
        });

        let runtimes = found
            .filter(|leftovers| !leftovers.runtimes.is_empty())
            .map(|leftovers| {
                leftovers.runtimes.iter().fold(
                    settings::section().title("Parts of Flatpak"),
                    |list, runtime| {
                        list.add(
                            settings::item::builder(runtime.name.as_str())
                                .description(format!("Version {}", runtime.version))
                                .control(text::body(cleanup::size(runtime.size))),
                        )
                    },
                )
            });
        let images = found
            .map(|leftovers| leftovers.images)
            .filter(|images| images.count > 0)
            .map(|images| {
                let label = match images.count {
                    1 => "1 image without a name".to_owned(),
                    count => format!("{count} images without a name"),
                };
                settings::section().title("Containers").add(
                    settings::item::builder(label)
                        .description("Left over from building images with podman")
                        .control(text::body(cleanup::size(images.size))),
                )
            });

        widget::column::with_capacity(3)
            .push(
                widget::column::with_capacity(4)
                    .push(text::title3(title))
                    .push_maybe((!detail.is_empty()).then(|| text::body(detail)))
                    .push_maybe(
                        cleaning.then(|| {
                            widget::progress_bar::indeterminate_linear().width(Length::Fill)
                        }),
                    )
                    .push_maybe(button)
                    .spacing(spacing.space_s),
            )
            .push_maybe(runtimes)
            .push_maybe(images)
            .spacing(spacing.space_l)
            .into()
    }

    fn automatic_updates_item(&self, description: &'static str) -> Element<'_, Message> {
        settings::item::builder("Automatic updates")
            .description(description)
            .control(
                widget::toggler(self.automatic_updates)
                    .on_toggle_maybe(self.busy.is_none().then_some(Message::AutomaticUpdates)),
            )
            .into()
    }
}

fn describe(prefix: &str, version: &Version) -> String {
    if version.built.is_empty() {
        format!("{prefix}: {}", version.name)
    } else {
        format!("{prefix}: {}, built {}", version.name, version.built)
    }
}

fn version_section<'a>(
    title: &'a str,
    version: &'a Version,
    show_image: bool,
) -> Element<'a, Message> {
    let row = |label: &'a str, value: &'a str| {
        (!value.is_empty()).then(|| settings::item(label, text::body(value)))
    };
    settings::section()
        .title(title)
        .add_maybe(row("Version", &version.name))
        .add_maybe(row("Built", &version.built))
        .add_maybe(show_image.then(|| row("Image", &version.image)).flatten())
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    About,
}

impl menu::Action for MenuAction {
    type Message = Message;

    fn message(&self) -> Message {
        match self {
            MenuAction::About => Message::ToggleAbout,
        }
    }
}
