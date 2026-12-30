//! The title bars of GNOME's apps, as the settings for title bars say. The names in capitals get their
//! values with those of the other stylesheets.

use crate::desktop::title_bar::{Button, Side, Style, TitleBar};

/// How GNOME calls the buttons, and on which side they are
pub fn layout(bar: TitleBar) -> String {
    let names = bar.buttons().into_iter().map(|button| match button {
        Button::Minimize => "minimize",
        Button::Maximize | Button::Restore => "maximize",
        Button::Close => "close",
    });
    let names = names.collect::<Vec<_>>().join(",");
    match bar.side {
        Side::Left => format!("{names}:"),
        Side::Right => format!(":{names}"),
    }
}

/// For apps with GTK 4
pub fn gtk4(bar: TitleBar) -> String {
    let height = bar.height;
    // What else is in a title bar has less room in a low one
    let part = (height - 6).min(34);
    // Words still need their height
    let around = (part / 2).saturating_sub(12).min(5);
    let inner = part - 2 * around;
    let mut sheet = format!(
        "
headerbar {{ min-height: {height}px; }}
headerbar > windowhandle > box {{ padding-top: 3px; padding-bottom: 3px; }}
toolbarview > .top-bar .collapse-spacing {{ padding-top: 0; padding-bottom: 0; }}
headerbar button:not(.card), headerbar entry, headerbar splitbutton > button {{ min-height: {inner}px; padding-top: {around}px; padding-bottom: {around}px; }}
"
    );
    if bar.tint {
        sheet += "window:not(:backdrop) headerbar { background-color: TINT; }\n";
    }
    sheet
        + &buttons(
            bar,
            "windowcontrols",
            "windowcontrols:hover",
            "windowcontrols > button",
            " > image",
        )
        + &format!(
            "windowcontrols {{ border-spacing: {}px; }}\nwindowcontrols > button {{ min-width: 0; min-height: 0; padding: 0; margin: 0; }}\n",
            size(bar).1
        )
}

/// For apps with GTK 3
pub fn gtk3(bar: TitleBar) -> String {
    let height = bar.height;
    let part = (height - 6).min(34);
    let mut sheet = format!(
        "
headerbar {{ min-height: {height}px; padding-top: 0; padding-bottom: 0; }}
headerbar button:not(.titlebutton), headerbar entry {{ min-height: {}px; padding-top: 3px; padding-bottom: 3px; margin-top: 3px; margin-bottom: 3px; }}
",
        part - 6
    );
    if bar.tint {
        sheet += "headerbar:not(:backdrop) { background: TINT; }\n";
    }
    let gap = size(bar).1;
    sheet
        + &buttons(
            bar,
            "headerbar",
            "headerbar button.titlebutton:hover",
            "headerbar button.titlebutton",
            "",
        )
        + &format!(
            "headerbar button.titlebutton {{ padding: 0; margin: 0 {}px; }}\n",
            f64::from(gap) / 2.0
        )
}

/// How wide and high a button is, and how far it is from the next
fn size(bar: TitleBar) -> ([u32; 2], u32) {
    let height = (bar.height - 6).min(28);
    match bar.style {
        Style::Plain => ([28, height], 2),
        Style::Round => ([height, height], 6),
        Style::Lines => ([26, height], 0),
        Style::Leaf => ([28, height], 3),
    }
}

/// The buttons in one of the four styles. `part` is what is drawn of a `button`.
fn buttons(bar: TitleBar, all: &str, near: &str, button: &str, part: &str) -> String {
    let [width, height] = size(bar).0;
    let mut sheet = format!(
        "{button}{part} {{ min-width: {width}px; min-height: {height}px; padding: 0; border-radius: ROUND; box-shadow: none; background-color: transparent; color: TEXT; }}
{button}:backdrop{part} {{ color: QUIET; }}
"
    );
    let is_gtk4 = !part.is_empty();
    sheet += &match bar.style {
        Style::Plain => format!("{button}:hover{part} {{ background-color: OFF; }}\n"),
        Style::Round => format!(
            "{button}{part} {{ background-color: OFF; }}
{button}:hover{part} {{ background-color: DOTS; color: SURFACE; }}
"
        ),
        Style::Lines => {
            // GTK 3 doesn't know whether the pointer is on a button beside this one
            let far = if is_gtk4 {
                let button = button.strip_prefix(all).unwrap_or(button);
                (
                    format!("{all}:not(:hover){button}"),
                    format!("{near}{button}"),
                )
            } else {
                (format!("{button}:not(:hover)"), near.to_owned())
            };
            let (far, near) = far;
            let line = |color: &str| {
                format!(
                    "background-image: linear-gradient({color}, {color}); background-repeat: no-repeat; background-position: center;"
                )
            };
            format!(
                "{far}{part} {{ color: transparent; background-size: 12px 3px; {} }}
{far}.maximize{part} {{ background-size: 16px 3px; }}
{far}.close:not(:backdrop){part} {{ {} }}
{near}{part} {{ background-image: none; }}
{button}:hover{part} {{ background-color: OFF; }}
",
                line("DOTS"),
                line("ACCENT"),
            )
        }
        Style::Leaf => {
            let back = if bar.tint { "TRACK" } else { "TINT" };
            format!(
                "{button}{part} {{ background-color: {back}; color: ACCENT; border-radius: 12px 3px 12px 3px; }}
{button}:backdrop{part} {{ background-color: OFF; color: QUIET; }}
{button}:hover{part} {{ background-color: {back}; color: ACCENT; border-radius: 3px 12px 3px 12px; }}
"
            )
        }
    };
    sheet
        + &format!(
            "{button}.close:hover{part} {{ background-color: DANGER_FILL; color: DANGER; }}\n"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::title_bar::Title;

    #[test]
    fn says_where_the_buttons_are() {
        let mut bar = TitleBar {
            style: Style::Plain,
            side: Side::Right,
            title: Title::Center,
            icon: false,
            tint: false,
            height: 36,
            minimize: true,
            maximize: true,
        };
        assert_eq!(layout(bar), ":minimize,maximize,close");
        bar.side = Side::Left;
        bar.minimize = false;
        assert_eq!(layout(bar), "close,maximize:");
    }
}
