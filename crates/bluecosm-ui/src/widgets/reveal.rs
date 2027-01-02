//! Scrolls a page so that what has just opened on it can be seen.

use iced::{
    Rectangle, Task, Vector,
    advanced::widget::{
        Id, Operation, operate,
        operation::{
            Outcome,
            scrollable::{AbsoluteOffset, Scrollable, scroll_by, scroll_to},
        },
    },
};

/// The names of the page that scrolls, and of what opens on it
pub(crate) const PAGE: Id = Id::new("page");
pub(crate) const OPENING: Id = Id::new("opening");
/// A setting row matched by search
pub(crate) const HIGHLIGHT: Id = Id::new("highlight");
/// What stays where it is on screen when something above it comes or goes
pub(crate) const STAYING: Id = Id::new("staying");

/// Scrolls just enough. Nothing happens if it can be seen already.
pub fn reveal<M: Send + 'static>() -> Task<M> {
    operate(Reveal::default())
}

/// Scrolls the page so the first highlighted search match is comfortably in view, and reports
/// whether a highlighted widget existed in the tree.
pub fn reveal_highlight() -> Task<bool> {
    operate(FindHighlight::default()).then(|action| match action {
        HighlightAction::FoundVisible => Task::done(true),
        HighlightAction::ScrollTo(y) => operate(scroll_to(
            PAGE,
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        ))
        .chain(Task::done(true)),
        HighlightAction::Missing => Task::done(false),
    })
}

/// Goes back to the start of the page, for another page.
pub fn to_top<M: Send + 'static>() -> Task<M> {
    operate(scroll_to(
        PAGE,
        AbsoluteOffset {
            x: None,
            y: Some(0.0),
        },
    ))
}

/// How far down on the page the part is that is to stay where it is
pub fn place() -> Task<f32> {
    operate(Place(None))
}

/// Scrolls by as much as that part has moved since it was at this place.
pub fn stay<M: Send + 'static>(before: f32) -> Task<M> {
    place().then(move |after| {
        operate(scroll_by(
            PAGE,
            AbsoluteOffset {
                x: 0.0,
                y: after - before,
            },
        ))
    })
}

struct Place(Option<f32>);

impl Operation<f32> for Place {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&STAYING) {
            self.0 = Some(bounds.y);
        }
    }

    fn finish(&self) -> Outcome<f32> {
        self.0.map_or(Outcome::None, Outcome::Some)
    }
}

#[derive(Default)]
struct Reveal {
    page: Option<(Rectangle, Vector)>,
    opening: Option<Rectangle>,
}

impl<T: 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&OPENING) {
            self.opening = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&PAGE) {
            self.page = Some((bounds, translation));
        }
    }

    fn finish(&self) -> Outcome<T> {
        let (Some((page, scrolled)), Some(opening)) = (self.page, self.opening) else {
            return Outcome::None;
        };
        let y = distance(page, opening, scrolled.y);
        if y > 0.0 {
            Outcome::Chain(Box::new(scroll_by(PAGE, AbsoluteOffset { x: 0.0, y })))
        } else {
            Outcome::None
        }
    }
}

enum HighlightAction {
    FoundVisible,
    ScrollTo(f32),
    Missing,
}

#[derive(Default)]
struct FindHighlight {
    page: Option<(Rectangle, Vector)>,
    target: Option<Rectangle>,
}

impl Operation<HighlightAction> for FindHighlight {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<HighlightAction>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&HIGHLIGHT) {
            self.target.get_or_insert(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&PAGE) {
            self.page = Some((bounds, translation));
        }
    }

    fn finish(&self) -> Outcome<HighlightAction> {
        let (Some((page, scrolled)), Some(target)) = (self.page, self.target) else {
            return Outcome::Some(HighlightAction::Missing);
        };
        let top = target.y - scrolled.y - page.y;
        let bottom = top + target.height;
        if top >= 24.0 && bottom <= page.height - 24.0 {
            return Outcome::Some(HighlightAction::FoundVisible);
        }
        let wanted = (target.y - page.y - 72.0).max(0.0);
        Outcome::Some(HighlightAction::ScrollTo(wanted))
    }
}

/// How far down to scroll to see all of it, or its start if it is taller than the page
fn distance(page: Rectangle, opening: Rectangle, scrolled: f32) -> f32 {
    let top = opening.y - scrolled - page.y;
    let hidden = top + opening.height - page.height;
    hidden.min(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_just_enough() {
        let area = |y, height| Rectangle {
            x: 0.0,
            y,
            width: 100.0,
            height,
        };
        let page = area(50.0, 400.0);
        assert!(distance(page, area(100.0, 100.0), 0.0) <= 0.0);
        assert_eq!(distance(page, area(400.0, 100.0), 0.0), 50.0);
        assert_eq!(distance(page, area(400.0, 100.0), 50.0), 0.0);
        assert_eq!(distance(page, area(400.0, 900.0), 0.0), 350.0);
    }
}
