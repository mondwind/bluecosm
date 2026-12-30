//! Words on one line that end in "…" if there isn't enough room for all of them.

use iced::{
    Color, Element, Font, Length, Pixels, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget,
        layout::{self, Limits, Node},
        renderer,
        text::{Paragraph as _, Text, paragraph},
        widget::{Operation, Tree, tree},
    },
    alignment, mouse,
    widget::text,
};

type Paragraph = <Renderer as iced::advanced::text::Renderer>::Paragraph;

pub struct Short<'a> {
    words: text::Fragment<'a>,
    size: f32,
    font: Font,
    color: Color,
}

impl<'a> Short<'a> {
    pub fn new(words: impl text::IntoFragment<'a>, size: f32, font: Font, color: Color) -> Self {
        Self {
            words: words.into_fragment(),
            size,
            font,
            color,
        }
    }
}

/// Words that take all the room they need, on one line
fn line(content: &str, size: f32, font: Font) -> Text<&str, Font> {
    Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    }
}

/// The start of the words that fits, with "…" after it, or None if all of them fit
fn cut(words: &str, fits: impl Fn(&str) -> bool) -> Option<String> {
    if fits(words) {
        return None;
    }
    let ends: Vec<usize> = words.char_indices().map(|(at, _)| at).collect();
    let short = |count: usize| format!("{}…", words[..ends[count]].trim_end());
    // The first count that is too much. Nothing at all always has to do.
    let (mut least, mut most) = (1, ends.len());
    while least < most {
        let middle = usize::midpoint(least, most);
        if fits(&short(middle)) {
            least = middle + 1;
        } else {
            most = middle;
        }
    }
    Some(short(least - 1))
}

impl<M> Widget<M, Theme, Renderer> for Short<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<paragraph::Plain<Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(paragraph::Plain::<Paragraph>::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &Limits) -> Node {
        let shown = tree.state.downcast_mut::<paragraph::Plain<Paragraph>>();
        let (size, font) = (self.size, self.font);
        layout::sized(limits, Length::Shrink, Length::Shrink, |limits| {
            // Widths are rounded on the way here
            let room = limits.max().width + 0.5;
            let fits =
                |words: &str| Paragraph::with_text(line(words, size, font)).min_width() <= room;
            let short = cut(&self.words, fits);
            let _ = shown.update(line(short.as_deref().unwrap_or(&self.words), size, font));
            shown.min_bounds()
        })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let shown = tree.state.downcast_ref::<paragraph::Plain<Paragraph>>();
        let color = text::Style {
            color: Some(self.color),
        };
        let bounds = layout.bounds();
        iced::advanced::widget::text::draw(renderer, style, bounds, shown.raw(), color, viewport);
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.text(None, layout.bounds(), &self.words);
    }
}

impl<'a, M: 'a> From<Short<'a>> for Element<'a, M> {
    fn from(short: Short<'a>) -> Self {
        Self::new(short)
    }
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn keeps_as_much_as_fits() {
        let within = |room| move |words: &str| words.chars().count() <= room;
        assert_eq!(cut("Papers", within(6)), None);
        assert_eq!(cut("Papers", within(5)).as_deref(), Some("Pape…"));
        assert_eq!(cut("Two words", within(5)).as_deref(), Some("Two…"));
        assert_eq!(cut("Grüße aus", within(4)).as_deref(), Some("Grü…"));
        assert_eq!(cut("Papers", within(0)).as_deref(), Some("…"));
        assert_eq!(cut("", within(0)), None);
    }
}
