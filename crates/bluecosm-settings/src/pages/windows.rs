//! The Windows & workspaces page: a tab for how workspaces work, one for windows and one for their
//! title bars. The pictures above act out what is set.

use std::{
    io,
    time::{Duration, Instant},
};

use crate::controls::shortcuts::{self, Action, All, System as SystemAction, only_super};
use bluecosm_core::config::{
    ACTIVE_HINT, CURSOR_FOLLOWS_FOCUS, EDGE_PULL, FOCUS_DELAY, FOCUS_FOLLOWS_CURSOR, HEADERS,
    Headers, MAXIMIZE_BUTTON, MINIMIZE_BUTTON, OnTyping, Setting, WORKSPACES, WorkspaceLayout,
    WorkspaceMode, Workspaces,
};
use bluecosm_core::hardware::wallpapers::{self, Display};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::Shown;
use bluecosm_ui::title_bar::{self, Buttons, Side, Style, Title, TitleBar};
use bluecosm_ui::widgets::miniature::{
    Screen,
    spaces::{self, COUNT, Over, SpacesPicture},
    windows::{self, FLOATING, Looks, WindowsPicture},
};
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::stage::Pointer;
use iced::{Element, Point, Task, Vector};

use crate::{Page, SearchItem, dock};

/// The pixels that COSMIC sets when it turns the pull of edges on
const EDGE: u32 = 10;
/// One step of the delay, in milliseconds, and the most it can be
const DELAY_STEP: u32 = 25;
const MOST_DELAY: u32 = 1000;
/// One step of the height of title bars, in pixels
const HEIGHT_STEP: u32 = 2;
/// How long the pictures show things that come and go
const TYPES: Duration = Duration::from_millis(900);
const OPENS: Duration = Duration::from_millis(1900);
const BUMPS: Duration = Duration::from_millis(140);

const SPACES: Page = Page::Windows(Tab::Workspaces);
const WINDOWS: Page = Page::Windows(Tab::Windows);
const TITLE_BARS: Page = Page::Windows(Tab::TitleBars);
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: SPACES,
        en_name: "Action on typing in the workspaces overview",
        localized: || crate::fl!("settings-windows-search-typing"),
    },
    SearchItem {
        page: SPACES,
        en_name: "Workspaces span displays",
        localized: || crate::fl!("settings-windows-span"),
    },
    SearchItem {
        page: SPACES,
        en_name: "Displays have separate workspaces",
        localized: || crate::fl!("settings-windows-separate"),
    },
    SearchItem {
        page: SPACES,
        en_name: "Workspaces orientation",
        localized: || crate::fl!("settings-windows-search-orientation"),
    },
    SearchItem {
        page: SPACES,
        en_name: "Go from the last workspace to the first",
        localized: || crate::fl!("settings-windows-wrap"),
    },
    SearchItem {
        page: WINDOWS,
        en_name: "Super key action",
        localized: || crate::fl!("settings-windows-super"),
    },
    SearchItem {
        page: WINDOWS,
        en_name: "Floating windows gravitate to nearby edges",
        localized: || crate::fl!("settings-windows-pull"),
    },
    SearchItem {
        page: WINDOWS,
        en_name: "Show active window hint",
        localized: || crate::fl!("settings-windows-hint"),
    },
    SearchItem {
        page: WINDOWS,
        en_name: "Focus follows cursor",
        localized: || crate::fl!("settings-windows-follows"),
    },
    SearchItem {
        page: WINDOWS,
        en_name: "Cursor follows focus",
        localized: || crate::fl!("settings-windows-goes-along"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Buttons of windows",
        localized: || crate::fl!("settings-windows-search-buttons"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Side of the window buttons",
        localized: || crate::fl!("settings-windows-search-side"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Show minimize button",
        localized: || crate::fl!("settings-windows-minimize"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Show maximize button",
        localized: || crate::fl!("settings-windows-maximize"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Height of title bars",
        localized: || crate::fl!("settings-windows-search-height"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Tint the active window",
        localized: || crate::fl!("settings-windows-tint"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Title in title bars",
        localized: || crate::fl!("settings-windows-search-title"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Show app icon",
        localized: || crate::fl!("settings-windows-app-icon"),
    },
    SearchItem {
        page: TITLE_BARS,
        en_name: "Use system title bars when possible",
        localized: || crate::fl!("settings-windows-system-headers"),
    },
];

fn typing_label(action: OnTyping) -> String {
    match action {
        OnTyping::None => crate::fl!("settings-none"),
        OnTyping::OpenLauncher => crate::fl!("settings-windows-open-launcher"),
        OnTyping::OpenApplications => crate::fl!("settings-windows-open-applications"),
    }
}

fn super_label(action: Option<SystemAction>) -> String {
    match action {
        Some(SystemAction::Launcher) => crate::fl!("settings-windows-open-launcher"),
        Some(SystemAction::WorkspaceOverview) => crate::fl!("settings-windows-open-workspaces"),
        Some(SystemAction::AppLibrary) => crate::fl!("settings-windows-open-applications"),
        Some(_) | None => crate::fl!("settings-none"),
    }
}

fn style_label(style: Style) -> String {
    match style {
        Style::Plain => crate::fl!("settings-windows-style-plain"),
        Style::Round => crate::fl!("settings-windows-style-round"),
        Style::Lines => crate::fl!("settings-windows-style-lines"),
        Style::Leaf => crate::fl!("settings-windows-style-leaf"),
    }
}

/// The parts of the page
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Workspaces,
    Windows,
    TitleBars,
}

#[derive(Debug, Clone)]
pub enum Message {
    Displays(Vec<Display>),
    Toggle(Fold),
    Typing(OnTyping),
    Mode(WorkspaceMode),
    Layout(WorkspaceLayout),
    Wrap,
    Super(Option<SystemAction>),
    Pull,
    Headers,
    Hint,
    Maximize,
    Minimize,
    Style(Style),
    Side(Side),
    Title(Title),
    AppIcon,
    Tint,
    Height(u32),
    Follows,
    Delay(u32),
    GoesAlong,
    /// An arrow next to a display in the picture
    Step(usize, bool),
    Point(Pointer),
    /// Something in the picture is over. A newer one has another number.
    Next(u64, Next),
}

/// What comes next in a picture
#[derive(Debug, Clone, Copy)]
pub enum Next {
    Settle,
    Typed,
    Close,
    Focus(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fold {
    Typing,
    Super,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Windows(message)
    }
}

/// Everything that is set here
struct Values {
    workspaces: Workspaces,
    /// What Super does by itself. None if that is nothing.
    on_super: Option<Action>,
    pull: u32,
    headers: Headers,
    hint: bool,
    follows: bool,
    delay: u32,
    goes_along: bool,
}

impl Values {
    fn read() -> Self {
        Self {
            workspaces: WORKSPACES.read(),
            on_super: All::read().user_of(&only_super()).cloned(),
            pull: EDGE_PULL.read(),
            headers: HEADERS.read(),
            hint: ACTIVE_HINT.read(),
            follows: FOCUS_FOLLOWS_CURSOR.read(),
            delay: FOCUS_DELAY.read().try_into().unwrap_or(MOST_DELAY),
            goes_along: CURSOR_FOLLOWS_FOCUS.read(),
        }
    }
}

/// How things are in the pictures
struct Scene {
    screens: Vec<Screen>,
    current: Vec<usize>,
    bump: Option<(usize, bool)>,
    over: Option<Over>,
    said: Option<String>,
    /// Counts what goes on, so that something newer isn't cut short
    turn: u64,

    at: Point,
    /// Where the pointer holds the floating window
    grip: Option<Vector>,
    focus: usize,
    pointed: Option<usize>,
    /// Whether the real pointer is on the picture, which then needs no other
    is_over: bool,
    /// The window that the pointer in the picture is on
    pointer: usize,
    waits: Option<(usize, Instant)>,
}

pub struct State {
    tab: Option<Tab>,
    values: Values,
    /// Also while another page is open, since this window has a title bar too
    bar: TitleBar,
    formats: Formats,
    open: Shown<Fold>,
    scene: Scene,
}

impl State {
    pub fn new() -> Self {
        Self {
            tab: None,
            values: Values::read(),
            bar: TitleBar::read(),
            formats: Formats::of_env(),
            open: Shown::new(240),
            scene: Scene {
                screens: Vec::new(),
                current: Vec::new(),
                bump: None,
                over: None,
                said: None,
                turn: 0,
                at: windows::START,
                grip: None,
                focus: 0,
                pointed: None,
                is_over: false,
                pointer: 0,
                waits: None,
            },
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.reset(now);
        self.tab = match page {
            Page::Windows(tab) => Some(tab),
            _ => None,
        };
        if self.tab.is_none() {
            return Task::none();
        }
        self.values = Values::read();
        Task::perform(wallpapers::displays(), Message::Displays)
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.scene.clear();
    }

    /// Follows the files, since COSMIC can change them too.
    pub fn refresh(&mut self) {
        self.bar = TitleBar::read();
        if self.tab.is_some() {
            self.values = Values::read();
        }
    }

    pub fn title_bar(&self) -> TitleBar {
        self.bar
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.tab.is_some() && (self.open.is_moving(now) || self.scene.waits.is_some())
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    fn save_workspaces(&mut self, change: impl FnOnce(&mut Workspaces)) {
        let mut workspaces = WORKSPACES.read();
        change(&mut workspaces);
        save(WORKSPACES, workspaces);
        self.values.workspaces = workspaces;
        self.scene.clear();
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Displays(displays) => {
                let screens = displays.into_iter().map(|display| Screen {
                    name: dock::label(&display),
                    id: display.id,
                    shape: display.shape,
                    is_built_in: display.is_built_in,
                });
                self.scene.screens = screens.collect();
                self.scene.current.resize(self.scene.screens.len(), 0);
            }
            Message::Toggle(fold) => {
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
            }
            Message::Typing(action) => {
                self.save_workspaces(|workspaces| workspaces.action_on_typing = action);
                // The picture shows what that does
                self.scene.over = Some(Over::Workspaces(true));
                return self.scene.after(TYPES, Next::Typed);
            }
            Message::Mode(mode) => {
                self.save_workspaces(|workspaces| workspaces.workspace_mode = mode);
                if mode == WorkspaceMode::Global {
                    let first = self.scene.current.first().copied().unwrap_or_default();
                    self.scene.current.fill(first);
                }
            }
            Message::Layout(layout) => {
                self.save_workspaces(|workspaces| workspaces.workspace_layout = layout);
            }
            Message::Wrap => {
                self.save_workspaces(|workspaces| {
                    workspaces.workspace_wraparound = !workspaces.workspace_wraparound;
                });
            }
            Message::Super(action) => {
                let mut all = All::read();
                match action.clone() {
                    Some(action) => all.give(Action::System(action), only_super()),
                    None => all.take_away(&only_super()),
                }
                if let Err(why) = all.save() {
                    eprintln!("The shortcut for Super wasn't saved: {why}");
                }
                self.values.on_super = action.clone().map(Action::System);
                self.scene.clear();
                self.scene.over = match action {
                    Some(SystemAction::Launcher) => Some(Over::Launcher),
                    Some(SystemAction::WorkspaceOverview) => Some(Over::Workspaces(false)),
                    Some(_) => Some(Over::Applications),
                    None => {
                        self.scene.said = Some(crate::fl!("settings-windows-said-super-none"));
                        None
                    }
                };
                return self.scene.after(OPENS, Next::Close);
            }
            Message::Pull => {
                let pull = if self.values.pull == 0 { EDGE } else { 0 };
                save(EDGE_PULL, pull);
                self.values.pull = pull;
            }
            Message::Headers => {
                let headers = match self.values.headers {
                    Headers::ServerSide => Headers::ClientSide,
                    Headers::ClientSide => Headers::ServerSide,
                };
                save(HEADERS, headers);
                self.values.headers = headers;
            }
            Message::Hint => flip(ACTIVE_HINT, &mut self.values.hint),
            Message::Maximize => flip(MAXIMIZE_BUTTON, &mut self.bar.maximize),
            Message::Minimize => flip(MINIMIZE_BUTTON, &mut self.bar.minimize),
            Message::Style(style) => {
                save(title_bar::STYLE, style);
                self.bar.style = style;
            }
            Message::Side(side) => {
                save(title_bar::SIDE, side);
                self.bar.side = side;
            }
            Message::Title(title) => {
                save(title_bar::TITLE, title);
                self.bar.title = title;
            }
            Message::AppIcon => flip(title_bar::ICON, &mut self.bar.icon),
            Message::Tint => flip(title_bar::TINT, &mut self.bar.tint),
            Message::Height(steps) => {
                self.bar.height = title_bar::LOWEST + steps * HEIGHT_STEP;
                save(title_bar::HEIGHT, self.bar.height);
            }
            Message::Follows => {
                flip(FOCUS_FOLLOWS_CURSOR, &mut self.values.follows);
                self.scene.clear();
            }
            Message::Delay(steps) => {
                self.values.delay = steps * DELAY_STEP;
                save(FOCUS_DELAY, self.values.delay.into());
            }
            Message::GoesAlong => {
                flip(CURSOR_FOLLOWS_FOCUS, &mut self.values.goes_along);
                // The picture switches to the other window, as a shortcut does
                self.scene.clear();
                self.scene.focus = 1 - self.scene.focus;
                self.scene.said = Some(if self.values.goes_along {
                    self.scene.pointer = self.scene.focus;
                    crate::fl!("settings-windows-said-pointer-follows")
                } else {
                    crate::fl!("settings-windows-said-pointer-stays")
                });
            }
            Message::Step(screen, on) => return self.step(screen, on),
            Message::Point(pointer) => return self.point(pointer, now),
            Message::Next(turn, next) if turn == self.scene.turn => {
                return self.next(next);
            }
            Message::Next(..) => {}
        }
        Task::none()
    }

    fn step(&mut self, screen: usize, on: bool) -> Task<Message> {
        let scene = &mut self.scene;
        scene.clear();
        let Some(from) = scene.current.get(screen).copied() else {
            return Task::none();
        };
        let is_global = self.values.workspaces.workspace_mode == WorkspaceMode::Global;
        let wraps = self.values.workspaces.workspace_wraparound;
        let Some(to) = spaces::step(from, on, wraps) else {
            scene.bump = Some((screen, on));
            scene.said = Some(if on {
                crate::fl!("settings-windows-said-last-workspace")
            } else {
                crate::fl!("settings-windows-said-first-workspace")
            });
            return scene.after(BUMPS, Next::Settle);
        };
        if is_global {
            scene.current.fill(to);
        } else {
            scene.current[screen] = to;
        }
        Task::none()
    }

    /// The pointer does something on the picture of the windows.
    fn point(&mut self, pointer: Pointer, now: Instant) -> Task<Message> {
        let scene = &mut self.scene;
        match pointer {
            Pointer::Press(at) => {
                let Some(window) = windows::window_at(scene.at, at) else {
                    return Task::none();
                };
                scene.clear();
                scene.focus = window;
                if window == FLOATING {
                    scene.grip = Some(at - scene.at);
                }
            }
            Pointer::At(at) => {
                scene.is_over = true;
                if let Some(grip) = scene.grip {
                    scene.at = windows::inside(at - grip);
                    return Task::none();
                }
                let pointed = windows::window_at(scene.at, at);
                if pointed == scene.pointed {
                    return Task::none();
                }
                scene.pointed = pointed;
                scene.waits = None;
                scene.turn += 1;
                if let Some(window) = pointed {
                    scene.pointer = window;
                    if self.values.follows && window != scene.focus {
                        scene.said = None;
                        scene.waits = Some((window, now));
                        let delay = Duration::from_millis(self.values.delay.into());
                        return scene.after(delay, Next::Focus(window));
                    }
                }
            }
            Pointer::Release(_) => {
                if scene.grip.take().is_some() && self.values.pull > 0 {
                    let at = windows::pulled(scene.at);
                    if at != scene.at {
                        scene.at = at;
                        scene.said = Some(crate::fl!("settings-windows-said-edge-pulled"));
                    }
                }
            }
            Pointer::Away => {
                scene.is_over = false;
                scene.pointed = None;
                scene.waits = None;
                scene.turn += 1;
            }
        }
        Task::none()
    }

    fn next(&mut self, next: Next) -> Task<Message> {
        let scene = &mut self.scene;
        match next {
            Next::Settle => scene.bump = None,
            Next::Typed => {
                scene.over = match self.values.workspaces.action_on_typing {
                    OnTyping::OpenLauncher => Some(Over::Launcher),
                    OnTyping::OpenApplications => Some(Over::Applications),
                    OnTyping::None => {
                        scene.said = Some(crate::fl!("settings-windows-said-typing-none"));
                        None
                    }
                };
                return scene.after(OPENS, Next::Close);
            }
            Next::Close => scene.over = None,
            Next::Focus(window) => {
                scene.focus = window;
                scene.waits = None;
            }
        }
        Task::none()
    }

    // What shows

    pub fn tabs(&self) -> Vec<(String, bool, crate::Message)> {
        let tabs = [
            (
                Tab::Workspaces,
                crate::fl!("settings-windows-tab-workspaces"),
            ),
            (Tab::Windows, crate::fl!("settings-windows-tab-windows")),
            (
                Tab::TitleBars,
                crate::fl!("settings-windows-tab-title-bars"),
            ),
        ];
        tabs.into_iter()
            .map(|(tab, name)| {
                (
                    name,
                    self.tab == Some(tab),
                    crate::Message::Go(Page::Windows(tab)),
                )
            })
            .collect()
    }

    pub fn picture(
        &self,
        kit: Colors,
        width: f32,
        now: Instant,
    ) -> Option<Element<'_, crate::Message>> {
        let scene = &self.scene;
        let values = &self.values;
        if self.tab == Some(Tab::Workspaces) {
            let is_global = values.workspaces.workspace_mode == WorkspaceMode::Global;
            let usual = match (scene.screens.len(), is_global) {
                (0, _) => return None,
                (1, _) => crate::fl!("settings-windows-caption-arrows"),
                (2, true) => crate::fl!("settings-windows-caption-two-together"),
                (_, true) => crate::fl!("settings-windows-caption-all-together"),
                (_, false) => crate::fl!("settings-windows-caption-each-own"),
            };
            let caption = scene.said.clone().unwrap_or(usual);
            let picture = SpacesPicture {
                screens: &scene.screens,
                is_vertical: values.workspaces.workspace_layout == WorkspaceLayout::Vertical,
                current: &scene.current,
                bump: scene.bump,
                over: scene.over,
                caption: caption.into(),
            };
            let on_step = |screen, on| Message::Step(screen, on).into();
            return Some(picture.view(kit, width, on_step));
        }
        let usual = if self.tab == Some(Tab::TitleBars) {
            crate::fl!("settings-windows-caption-title-bars")
        } else if values.follows {
            crate::fl!("settings-windows-caption-follows")
        } else {
            crate::fl!("settings-windows-caption-click")
        };
        let waits = scene.waits.map(|(window, since)| {
            let passed = now.saturating_duration_since(since).as_secs_f32() * 1000.0;
            (window, (passed / values.delay.max(1) as f32).min(1.0))
        });
        let caption = scene.said.clone().unwrap_or(usual);
        let picture = WindowsPicture {
            looks: Looks {
                system_headers: values.headers == Headers::ServerSide,
                hint: values.hint,
                bar: self.bar,
            },
            at: scene.at,
            is_held: scene.grip.is_some(),
            focus: scene.focus,
            waits,
            pointer: (!scene.is_over && self.tab == Some(Tab::Windows)).then_some(scene.pointer),
            over: scene.over,
            caption: caption.into(),
        };
        let on_pointer = |pointer| Message::Point(pointer).into();
        Some(picture.view(kit, width, on_pointer))
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let groups = match self.tab {
            Some(Tab::Windows) => self.view_windows(kit, now),
            Some(Tab::TitleBars) => self.view_title_bars(kit),
            _ => self.view_workspaces(kit, now),
        };
        kit.groups(groups)
    }

    fn view_workspaces(&self, kit: Colors, now: Instant) -> Vec<Group<'_, crate::Message>> {
        let used = &self.values.workspaces;
        let typing = [
            OnTyping::None,
            OnTyping::OpenLauncher,
            OnTyping::OpenApplications,
        ]
        .map(|action| {
            let set = Message::Typing(action);
            (typing_label(action), action == used.action_on_typing, set)
        });
        let mode = |name: String, mode| {
            let on = used.workspace_mode == mode;
            kit.pick(name, on, Message::Mode(mode).into())
        };
        let layout = |name: String, layout| {
            let on = used.workspace_layout == layout;
            kit.pick(name, on, Message::Layout(layout).into())
        };
        vec![
            group(
                Some(crate::fl!("settings-windows-group-overview")),
                self.choices(
                    kit,
                    crate::fl!("settings-windows-typing"),
                    Fold::Typing,
                    now,
                    typing.into(),
                ),
            ),
            group(
                Some(crate::fl!("settings-windows-group-multi-monitor")),
                vec![
                    mode(crate::fl!("settings-windows-span"), WorkspaceMode::Global),
                    mode(
                        crate::fl!("settings-windows-separate"),
                        WorkspaceMode::OutputBound,
                    ),
                ],
            ),
            group(
                Some(crate::fl!("settings-windows-search-orientation")),
                vec![
                    layout(
                        crate::fl!("settings-windows-vertical"),
                        WorkspaceLayout::Vertical,
                    ),
                    layout(
                        crate::fl!("settings-windows-horizontal"),
                        WorkspaceLayout::Horizontal,
                    ),
                ],
            ),
            group(
                Some(crate::fl!("settings-windows-group-navigation")),
                vec![kit.toggle(
                    crate::fl!("settings-windows-wrap"),
                    Some(crate::fl!("settings-windows-wrap-note").into()),
                    used.workspace_wraparound,
                    Message::Wrap.into(),
                )],
            ),
        ]
    }

    fn view_windows(&self, kit: Colors, now: Instant) -> Vec<Group<'_, crate::Message>> {
        let values = &self.values;
        let mut on_super: Vec<_> = [
            Some(SystemAction::Launcher),
            Some(SystemAction::WorkspaceOverview),
            Some(SystemAction::AppLibrary),
            None,
        ]
        .map(|action| {
            let on = values.on_super == action.clone().map(Action::System);
            (super_label(action.clone()), on, Message::Super(action))
        })
        .into();
        let known = on_super.iter().any(|(_, on, _)| *on);
        let other = values.on_super.as_ref().filter(|_| !known);
        let other = other.map(shortcuts::name);
        let mut first = self.super_key(kit, now, &mut on_super, other);
        first.push(kit.toggle(
            crate::fl!("settings-windows-pull"),
            None,
            values.pull > 0,
            Message::Pull.into(),
        ));
        first.push(kit.toggle(
            crate::fl!("settings-windows-hint"),
            None,
            values.hint,
            Message::Hint.into(),
        ));
        if values.hint {
            first.push(kit.inner_page(
                crate::fl!("settings-windows-hint-size-color"),
                crate::fl!("settings-page-appearance"),
                crate::Message::Go(Page::Appearance),
            ));
        }

        let follows = Message::Follows.into();
        let mut focus = vec![kit.toggle(
            crate::fl!("settings-windows-follows"),
            None,
            values.follows,
            follows,
        )];
        if values.follows {
            let steps = |delay: u32| delay.min(MOST_DELAY) / DELAY_STEP;
            let num = self.formats.number(i64::from(values.delay), 0);
            let max_num = self.formats.number(i64::from(MOST_DELAY), 0);
            let max_ms = crate::fl!("settings-ms", value = max_num.as_str());
            focus.push(kit.amount_for(
                (crate::fl!("settings-delay"), 132.0),
                (crate::fl!("settings-ms", value = num.as_str()), &max_ms),
                [steps(values.delay), steps(MOST_DELAY)],
                Some(steps(FOCUS_DELAY.usual() as u32)),
                |steps| Message::Delay(steps).into(),
            ));
        }
        focus.push(kit.toggle(
            crate::fl!("settings-windows-goes-along"),
            None,
            values.goes_along,
            Message::GoesAlong.into(),
        ));
        vec![
            group(None, first),
            group(Some(crate::fl!("settings-windows-group-focus")), focus),
        ]
    }

    fn view_title_bars(&self, kit: Colors) -> Vec<Group<'_, crate::Message>> {
        let bar = self.bar;
        let styles = [Style::Plain, Style::Round, Style::Lines, Style::Leaf].map(|style| {
            let set = Message::Style(style).into();
            kit.button_sample(
                Buttons::sample(style, kit),
                style_label(style),
                style == bar.style,
                set,
            )
        });
        let side = |name: String, side| (name, side == bar.side, Message::Side(side).into());
        let title = |name: String, title| (name, title == bar.title, Message::Title(title).into());
        let steps = |height: u32| (height - title_bar::LOWEST) / HEIGHT_STEP;
        let height_num = self.formats.number(i64::from(bar.height), 0);
        let max_num = self.formats.number(i64::from(title_bar::HIGHEST), 0);
        let max_px = crate::fl!("settings-px", value = max_num.as_str());
        vec![
            group(
                Some(crate::fl!("settings-windows-group-buttons")),
                vec![
                    kit.button_samples(styles.into()),
                    kit.either(
                        crate::fl!("settings-windows-side"),
                        None,
                        [
                            side(crate::fl!("settings-left"), Side::Left),
                            side(crate::fl!("settings-right"), Side::Right),
                        ],
                    ),
                    kit.toggle(
                        crate::fl!("settings-windows-minimize"),
                        None,
                        bar.minimize,
                        Message::Minimize.into(),
                    ),
                    kit.toggle(
                        crate::fl!("settings-windows-maximize"),
                        None,
                        bar.maximize,
                        Message::Maximize.into(),
                    ),
                    kit.remark(crate::fl!("settings-windows-buttons-remark")),
                ],
            ),
            group(
                Some(crate::fl!("settings-windows-group-title-bar")),
                vec![
                    kit.amount_for(
                        (crate::fl!("settings-windows-height"), 132.0),
                        (
                            crate::fl!("settings-px", value = height_num.as_str()),
                            &max_px,
                        ),
                        [steps(bar.height), steps(title_bar::HIGHEST)],
                        Some(steps(title_bar::HEIGHT.usual())),
                        |steps| Message::Height(steps).into(),
                    ),
                    kit.toggle(
                        crate::fl!("settings-windows-tint"),
                        Some(crate::fl!("settings-windows-tint-note").into()),
                        bar.tint,
                        Message::Tint.into(),
                    ),
                    kit.inner_page(
                        crate::fl!("settings-windows-round-corners"),
                        crate::fl!("settings-page-appearance"),
                        crate::Message::Go(Page::Appearance),
                    ),
                ],
            ),
            group(
                Some(crate::fl!("settings-windows-group-no-own-bar")),
                vec![
                    kit.either(
                        crate::fl!("settings-windows-title-label"),
                        None,
                        [
                            title(crate::fl!("settings-windows-title-side"), Title::Side),
                            title(crate::fl!("settings-windows-title-center"), Title::Center),
                            title(crate::fl!("settings-windows-title-hidden"), Title::Hidden),
                        ],
                    ),
                    kit.toggle(
                        crate::fl!("settings-windows-app-icon"),
                        None,
                        bar.icon,
                        Message::AppIcon.into(),
                    ),
                    kit.toggle(
                        crate::fl!("settings-windows-system-headers"),
                        Some(crate::fl!("settings-windows-system-headers-note").into()),
                        self.values.headers == Headers::ServerSide,
                        Message::Headers.into(),
                    ),
                ],
            ),
        ]
    }

    /// The row for Super, which can also have another shortcut from the Keyboard page
    fn super_key(
        &self,
        kit: Colors,
        now: Instant,
        choices: &mut Vec<(String, bool, Message)>,
        other: Option<String>,
    ) -> Vec<Element<'_, crate::Message>> {
        let used = choices.iter().find(|(_, on, _)| *on);
        let used = other.unwrap_or_else(|| used.map_or_else(String::new, |it| it.0.clone()));
        self.unfolding(
            kit,
            crate::fl!("settings-windows-super"),
            Fold::Super,
            now,
            used,
            std::mem::take(choices),
        )
    }

    fn choices(
        &self,
        kit: Colors,
        name: String,
        fold: Fold,
        now: Instant,
        choices: Vec<(String, bool, Message)>,
    ) -> Vec<Element<'_, crate::Message>> {
        let used = choices.iter().find(|(_, on, _)| *on);
        let used = used.map_or_else(String::new, |(name, ..)| name.clone());
        self.unfolding(kit, name, fold, now, used, choices)
    }

    /// A row with the choice in use, and all of them under it
    fn unfolding(
        &self,
        kit: Colors,
        name: String,
        fold: Fold,
        now: Instant,
        used: String,
        choices: Vec<(String, bool, Message)>,
    ) -> Vec<Element<'_, crate::Message>> {
        let open = self.open.at(&fold, now);
        let opens = self.open.current() == Some(&fold);
        let mut rows = vec![kit.unfold(name, used, open, Message::Toggle(fold).into())];
        if opens || open > 0.0 {
            let choices = choices.into_iter();
            let picks = choices.map(|(name, on, set)| kit.pick_under(name, on, set.into()));
            rows.push(kit.slide(kit.picks_in_line(picks.collect()), open, opens));
        }
        rows
    }
}

impl Scene {
    /// Ends what goes on in the picture.
    fn clear(&mut self) {
        self.turn += 1;
        self.bump = None;
        self.over = None;
        self.said = None;
        self.grip = None;
        self.waits = None;
        self.pointed = None;
        debug_assert!(self.current.iter().all(|space| *space < COUNT));
    }

    fn after(&mut self, time: Duration, next: Next) -> Task<Message> {
        self.turn += 1;
        let turn = self.turn;
        Task::perform(tokio::time::sleep(time), move |()| {
            Message::Next(turn, next)
        })
    }
}

fn group<'a>(
    title: Option<String>,
    rows: Vec<Element<'a, crate::Message>>,
) -> Group<'a, crate::Message> {
    Group {
        title: title.map(Into::into),
        rows,
    }
}

fn save<T: Copy + serde::Serialize + serde::de::DeserializeOwned>(setting: Setting<T>, value: T) {
    let done: io::Result<()> = setting.write(value);
    if let Err(why) = done {
        eprintln!("A setting of the windows wasn't saved: {why}");
    }
}

fn flip(setting: Setting<bool>, value: &mut bool) {
    *value = !*value;
    save(setting, *value);
}
