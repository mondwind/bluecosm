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

use crate::{Found, Page, dock};

const TYPING: &str = "Action on typing";
const SPAN: &str = "Workspaces span displays";
const SEPARATE: &str = "Displays have separate workspaces";
const WRAP: &str = "Go from the last workspace to the first";
const SUPER: &str = "Super key action";
const PULL: &str = "Floating windows gravitate to nearby edges";
const SYSTEM_HEADERS: &str = "Use system title bars when possible";
const HINT: &str = "Show active window hint";
const MAXIMIZE: &str = "Show maximize button";
const MINIMIZE: &str = "Show minimize button";
const HEIGHT: &str = "Height";
const TINT: &str = "Tint the active window";
const APP_ICON: &str = "Show app icon";
const FOLLOWS: &str = "Focus follows cursor";
const DELAY: &str = "Delay";
const GOES_ALONG: &str = "Cursor follows focus";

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
pub const SETTINGS: &[Found] = &[
    Found(SPACES, "Action on typing in the workspaces overview"),
    Found(SPACES, SPAN),
    Found(SPACES, SEPARATE),
    Found(SPACES, "Workspaces orientation"),
    Found(SPACES, WRAP),
    Found(WINDOWS, SUPER),
    Found(WINDOWS, PULL),
    Found(WINDOWS, HINT),
    Found(WINDOWS, FOLLOWS),
    Found(WINDOWS, GOES_ALONG),
    Found(TITLE_BARS, "Buttons of windows"),
    Found(TITLE_BARS, "Side of the window buttons"),
    Found(TITLE_BARS, MINIMIZE),
    Found(TITLE_BARS, MAXIMIZE),
    Found(TITLE_BARS, "Height of title bars"),
    Found(TITLE_BARS, TINT),
    Found(TITLE_BARS, "Title in title bars"),
    Found(TITLE_BARS, APP_ICON),
    Found(TITLE_BARS, SYSTEM_HEADERS),
];

const ON_TYPING: [(OnTyping, &str); 3] = [
    (OnTyping::None, "None"),
    (OnTyping::OpenLauncher, "Open Launcher"),
    (OnTyping::OpenApplications, "Open Applications"),
];
const ON_SUPER: [(Option<SystemAction>, &str); 4] = [
    (Some(SystemAction::Launcher), "Open Launcher"),
    (Some(SystemAction::WorkspaceOverview), "Open Workspaces"),
    (Some(SystemAction::AppLibrary), "Open Applications"),
    (None, "None"),
];

const STYLES: [(Style, &str); 4] = [
    (Style::Plain, "Plain"),
    (Style::Round, "Round"),
    (Style::Lines, "Lines"),
    (Style::Leaf, "Leaf"),
];

/// The parts of the page
#[derive(Debug, Clone, Copy, PartialEq)]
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
    said: Option<&'static str>,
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
    open: Shown<Fold>,
    scene: Scene,
}

impl State {
    pub fn new() -> Self {
        Self {
            tab: None,
            values: Values::read(),
            bar: TitleBar::read(),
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
                        self.scene.said = Some("Super does nothing on its own");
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
                    "Another window gets the focus, and the pointer goes with it"
                } else {
                    "Another window gets the focus, and the pointer stays"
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
                "This is the last workspace"
            } else {
                "This is the first workspace"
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
                        scene.said = Some("The edge pulled it closer");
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
                        scene.said = Some("Typing in the overview does nothing");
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

    pub fn tabs(&self, kit: Colors) -> Element<'_, crate::Message> {
        let tabs = [
            (Tab::Workspaces, "Workspaces"),
            (Tab::Windows, "Windows"),
            (Tab::TitleBars, "Title bars"),
        ];
        kit.tabs(tabs.map(|(tab, name)| {
            let go = crate::Message::Go(Page::Windows(tab));
            (name, self.tab == Some(tab), go)
        }))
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
                (1, _) => "The arrows go through the workspaces",
                (2, true) => "Both displays change workspace together",
                (_, true) => "All displays change workspace together",
                (_, false) => "Each display changes workspace on its own",
            };
            let picture = SpacesPicture {
                screens: &scene.screens,
                is_vertical: values.workspaces.workspace_layout == WorkspaceLayout::Vertical,
                current: &scene.current,
                bump: scene.bump,
                over: scene.over,
                caption: scene.said.unwrap_or(usual),
            };
            let on_step = |screen, on| Message::Step(screen, on).into();
            return Some(picture.view(kit, width, on_step));
        }
        let usual = if self.tab == Some(Tab::TitleBars) {
            "Windows change right away, also this one"
        } else if values.follows {
            "Point at a window to focus it"
        } else {
            "Click a window to focus it"
        };
        let waits = scene.waits.map(|(window, since)| {
            let passed = now.saturating_duration_since(since).as_secs_f32() * 1000.0;
            (window, (passed / values.delay.max(1) as f32).min(1.0))
        });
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
            caption: scene.said.unwrap_or(usual),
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
        let typing = ON_TYPING.map(|(action, name)| {
            let set = Message::Typing(action);
            (name, action == used.action_on_typing, set)
        });
        let mode = |name, mode| {
            let on = used.workspace_mode == mode;
            kit.pick(name, on, Message::Mode(mode).into())
        };
        let layout = |name, layout| {
            let on = used.workspace_layout == layout;
            kit.pick(name, on, Message::Layout(layout).into())
        };
        vec![
            group(
                Some("Workspaces overview"),
                self.choices(kit, TYPING, Fold::Typing, now, typing.into()),
            ),
            group(
                Some("Multi-monitor behavior"),
                vec![
                    mode(SPAN, WorkspaceMode::Global),
                    mode(SEPARATE, WorkspaceMode::OutputBound),
                ],
            ),
            group(
                Some("Workspaces orientation"),
                vec![
                    layout("Vertical", WorkspaceLayout::Vertical),
                    layout("Horizontal", WorkspaceLayout::Horizontal),
                ],
            ),
            group(
                Some("Navigation"),
                vec![kit.toggle(
                    WRAP,
                    Some("With keyboard shortcuts and gestures"),
                    used.workspace_wraparound,
                    Message::Wrap.into(),
                )],
            ),
        ]
    }

    fn view_windows(&self, kit: Colors, now: Instant) -> Vec<Group<'_, crate::Message>> {
        let values = &self.values;
        let mut on_super: Vec<_> = ON_SUPER
            .map(|(action, name)| {
                let on = values.on_super == action.clone().map(Action::System);
                (name.to_owned(), on, Message::Super(action))
            })
            .into();
        let known = on_super.iter().any(|(_, on, _)| *on);
        let other = values.on_super.as_ref().filter(|_| !known);
        let other = other.map(shortcuts::name);
        let mut first = self.super_key(kit, now, &mut on_super, other);
        first.push(kit.toggle(PULL, None, values.pull > 0, Message::Pull.into()));
        first.push(kit.toggle(HINT, None, values.hint, Message::Hint.into()));
        if values.hint {
            first.push(kit.inner_page(
                "Size and color of the hint",
                "Appearance",
                crate::Message::Go(Page::Appearance),
            ));
        }

        let follows = Message::Follows.into();
        let mut focus = vec![kit.toggle(FOLLOWS, None, values.follows, follows)];
        if values.follows {
            let steps = |delay: u32| delay.min(MOST_DELAY) / DELAY_STEP;
            focus.push(kit.amount_for(
                (DELAY, 132.0),
                (format!("{} ms", values.delay), "1000 ms"),
                [steps(values.delay), steps(MOST_DELAY)],
                Some(steps(FOCUS_DELAY.usual() as u32)),
                |steps| Message::Delay(steps).into(),
            ));
        }
        focus.push(kit.toggle(
            GOES_ALONG,
            None,
            values.goes_along,
            Message::GoesAlong.into(),
        ));
        vec![group(None, first), group(Some("Focus navigation"), focus)]
    }

    fn view_title_bars(&self, kit: Colors) -> Vec<Group<'_, crate::Message>> {
        let bar = self.bar;
        let styles = STYLES.map(|(style, name)| {
            let set = Message::Style(style).into();
            kit.button_sample(Buttons::sample(style, kit), name, style == bar.style, set)
        });
        let side = |name, side| (name, side == bar.side, Message::Side(side).into());
        let title = |name, title| (name, title == bar.title, Message::Title(title).into());
        let steps = |height: u32| (height - title_bar::LOWEST) / HEIGHT_STEP;
        vec![
            group(
                Some("Buttons"),
                vec![
                    kit.button_samples(styles.into()),
                    kit.either(
                        "Side",
                        None,
                        [side("Left", Side::Left), side("Right", Side::Right)],
                    ),
                    kit.toggle(MINIMIZE, None, bar.minimize, Message::Minimize.into()),
                    kit.toggle(MAXIMIZE, None, bar.maximize, Message::Maximize.into()),
                    kit.remark("COSMIC's own apps only follow which buttons there are. Apps made for GNOME change their look when they open again."),
                ],
            ),
            group(
                Some("Title bar"),
                vec![
                    kit.amount_for(
                        (HEIGHT, 132.0),
                        (format!("{} px", bar.height), "48 px"),
                        [steps(bar.height), steps(title_bar::HIGHEST)],
                        Some(steps(title_bar::HEIGHT.usual())),
                        |steps| Message::Height(steps).into(),
                    ),
                    kit.toggle(
                        TINT,
                        Some("Its title bar takes a little of the accent color"),
                        bar.tint,
                        Message::Tint.into(),
                    ),
                    kit.inner_page(
                        "Round corners",
                        "Appearance",
                        crate::Message::Go(Page::Appearance),
                    ),
                ],
            ),
            group(
                Some("Only for apps without a title bar of their own"),
                vec![
                    kit.either(
                        "Title",
                        None,
                        [
                            title("At the side", Title::Side),
                            title("Centered", Title::Center),
                            title("Hidden", Title::Hidden),
                        ],
                    ),
                    kit.toggle(APP_ICON, None, bar.icon, Message::AppIcon.into()),
                    kit.toggle(
                        SYSTEM_HEADERS,
                        Some("Some apps always draw their own"),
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
        self.unfolding(kit, SUPER, Fold::Super, now, used, std::mem::take(choices))
    }

    fn choices(
        &self,
        kit: Colors,
        name: &'static str,
        fold: Fold,
        now: Instant,
        choices: Vec<(&'static str, bool, Message)>,
    ) -> Vec<Element<'_, crate::Message>> {
        let used = choices.iter().find(|(_, on, _)| *on);
        let used = used.map_or("", |(name, ..)| name).to_owned();
        let choices = choices.into_iter();
        let choices = choices.map(|(name, on, set)| (name.to_owned(), on, set));
        self.unfolding(kit, name, fold, now, used, choices.collect())
    }

    /// A row with the choice in use, and all of them under it
    fn unfolding(
        &self,
        kit: Colors,
        name: &'static str,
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
    title: Option<&'static str>,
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
