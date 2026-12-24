//! Scrolls a page.

use iced::{
    Task,
    advanced::widget::{
        Id, operate,
        operation::scrollable::{AbsoluteOffset, scroll_to},
    },
};

/// The name of the page that scrolls
pub(crate) const PAGE: Id = Id::new("page");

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
