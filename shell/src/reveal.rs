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
/// What stays where it is on screen when something above it comes or goes
pub(crate) const STAYING: Id = Id::new("staying");

/// Scrolls just enough. Nothing happens if it can be seen already.
pub fn reveal<M: Send + 'static>() -> Task<M> {
    operate(Reveal::default())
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
