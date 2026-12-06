//! Title Card: a node that takes a picture and a text and gives back the
//! picture with the text written across its lower part.
//!
//! Wire a video, a still or a camera to `picture` and a Text node to `text`.
//! HyprZero asks for the node's picture on every frame the graph needs, so
//! the title follows the video and changes as the text is edited. Without a
//! picture the title stands on a dark card of the project's frame size. The
//! letters come from a small pixel font kept in this file: a Rudiment needs
//! no other crate to draw. The size of the letters is the node's saved state,
//! set in the Inspector.
use hyprzero_rudiment_sdk::prelude::*;

/// Rows of a glyph, top first; the five low bits are its columns.
type Glyph = [u8; 7];
const BOX: Glyph = [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F];

fn glyph(letter: char) -> Glyph {
    match letter {
        ' ' => [0; 7],
        'A' | 'А' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' | 'В' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' | 'С' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' | 'Е' | 'Ё' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' | 'Н' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' | 'К' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' | 'М' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' | 'О' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' | 'Р' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' | 'Т' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' | 'Х' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        'Б' => [0x1F, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x1E],
        'Г' => [0x1F, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10],
        'Д' => [0x06, 0x0A, 0x0A, 0x0A, 0x0A, 0x1F, 0x11],
        'Ж' => [0x15, 0x15, 0x0E, 0x04, 0x0E, 0x15, 0x15],
        'З' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        'И' => [0x11, 0x11, 0x13, 0x15, 0x19, 0x11, 0x11],
        'Й' => [0x0A, 0x04, 0x11, 0x13, 0x15, 0x19, 0x11],
        'Л' => [0x07, 0x09, 0x09, 0x09, 0x09, 0x09, 0x11],
        'П' => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11],
        'У' => [0x11, 0x11, 0x11, 0x0F, 0x01, 0x11, 0x0E],
        'Ф' => [0x04, 0x0E, 0x15, 0x15, 0x0E, 0x04, 0x04],
        'Ц' => [0x12, 0x12, 0x12, 0x12, 0x12, 0x1F, 0x01],
        'Ч' => [0x11, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x01],
        'Ш' => [0x15, 0x15, 0x15, 0x15, 0x15, 0x15, 0x1F],
        'Щ' => [0x15, 0x15, 0x15, 0x15, 0x15, 0x1F, 0x01],
        'Ъ' => [0x18, 0x08, 0x08, 0x0E, 0x09, 0x09, 0x0E],
        'Ы' => [0x11, 0x11, 0x11, 0x19, 0x15, 0x15, 0x19],
        'Ь' => [0x10, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x1E],
        'Э' => [0x0E, 0x11, 0x01, 0x07, 0x01, 0x11, 0x0E],
        'Ю' => [0x12, 0x15, 0x15, 0x1D, 0x15, 0x15, 0x12],
        'Я' => [0x0F, 0x11, 0x11, 0x0F, 0x05, 0x09, 0x11],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '-' | '–' | '—' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '\'' | '’' => [0x0C, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        '/' => [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        // A letter this font does not have still takes its place.
        _ => BOX,
    }
}

/// A glyph's cell: five columns and a gap, seven rows.
const ADVANCE: u32 = 6;
const ROWS: u32 = 7;
/// The node's saved letter sizes, in pixels of the picture for one of the
/// font's.
const SIZES: std::ops::RangeInclusive<u32> = 1..=32;
const LONGEST: usize = 120;

/// The letters of a title: one line, upper case, no control characters.
fn letters(text: &str) -> Vec<char> {
    text.lines()
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|letter| !letter.is_control())
        .flat_map(char::to_uppercase)
        .take(LONGEST)
        .collect()
}

/// The letter size that suits a picture: the saved one, else by its height,
/// made smaller until the line fits the width.
fn letter_size(saved: Option<u32>, width: u32, height: u32, count: u32) -> u32 {
    let wanted = saved
        .unwrap_or(height / 90)
        .clamp(*SIZES.start(), *SIZES.end());
    let widest = width.saturating_sub(4) / (count.max(1) * ADVANCE);
    wanted.min(widest).max(1)
}

/// Write a title across the lower part of a picture, on a darkened band.
fn write(frame: &mut Frame, text: &str, saved: Option<u32>) {
    let line = letters(text);
    if line.is_empty() || frame.width < ADVANCE || frame.height < ROWS + 2 {
        return;
    }
    let size = letter_size(saved, frame.width, frame.height, line.len() as u32);
    let band = (ROWS * size + 2 * size).min(frame.height);
    let top = frame.height - band - (frame.height / 20).min(frame.height - band);
    frame.fill(0, top, frame.width, band, [0, 0, 0, 170]);
    let wide = line.len() as u32 * ADVANCE * size - size;
    let left = frame.width.saturating_sub(wide) / 2;
    for (place, letter) in line.iter().enumerate() {
        let glyph = glyph(*letter);
        let x = left + place as u32 * ADVANCE * size;
        for (row, bits) in glyph.iter().enumerate() {
            for column in 0..5 {
                if bits & (0x10 >> column) != 0 {
                    frame.fill(
                        x + column * size,
                        top + size + row as u32 * size,
                        size,
                        size,
                        [255, 255, 255, 255],
                    );
                }
            }
        }
    }
}

#[derive(Default)]
struct TitleCard;

fn saved_size(state: &Json) -> Option<u32> {
    state["letter"]
        .as_u64()
        .map(|size| (size as u32).clamp(*SIZES.start(), *SIZES.end()))
}

impl Rudiment for TitleCard {
    fn new(_hypr: &Hypr) -> Self {
        Self
    }

    fn command(&mut self, command: &Command, _hypr: &Hypr) -> Result<Json> {
        Err(Error::failed(format!("Unknown command {}", command.id)))
    }

    /// The node's picture for one frame.
    fn render(&mut self, render: &Render<'_>, _hypr: &Hypr) -> Result<Frame> {
        let mut frame = match render.picture("picture") {
            Some(picture) => picture.to_frame(),
            // Nothing wired: a dark card of the project's frame size.
            None => Frame::filled(
                render.size[0].clamp(16, 4096),
                render.size[1].clamp(16, 4096),
                [18, 20, 26, 255],
            ),
        };
        write(
            &mut frame,
            render.text("text").unwrap_or_default(),
            saved_size(render.state),
        );
        Ok(frame)
    }

    /// The Inspector and the node's window: the size of the letters.
    fn view(&mut self, view: &View, ui: &mut Ui, _hypr: &Hypr) {
        let saved = view
            .project
            .as_ref()
            .zip(view.instance.parse::<u64>().ok())
            .and_then(|(project, id)| {
                project
                    .query("program-node", Json::object().with("id", id))
                    .ok()
            })
            .and_then(|read| saved_size(&read["value"]["state"]));
        ui.label("Wire a picture and a text to this node");
        ui.slider("letter", f64::from(saved.unwrap_or(0)))
            .range(0., f64::from(*SIZES.end()))
            .label("Letter size")
            .unit("px");
        ui.label(match saved {
            Some(_) => "0 fits the letters to the picture",
            None => "The letters fit the picture",
        });
    }

    fn input(&mut self, view: &View, element: &str, input: &Input, hypr: &Hypr) -> bool {
        let (Some(project), Ok(id), "letter", Input::Commit(size)) = (
            view.project.as_ref(),
            view.instance.parse::<u64>(),
            element,
            input,
        ) else {
            return false;
        };
        // Zero forgets the saved size: the letters fit the picture again.
        let state = match size.round() as u32 {
            0 => Json::object(),
            size => Json::object().with("letter", size),
        };
        let saved = project.edit(
            "Title Card: letter size",
            vec![(
                "set-program-node-state",
                Json::object().with("id", id).with("state", state),
            )],
        );
        if let Err(error) = saved {
            hypr.log(&format!("Title Card: {error}"));
        }
        true
    }
}

rudiment!(TitleCard);

#[cfg(test)]
mod tests {
    use super::*;

    fn white(frame: &Frame) -> usize {
        frame
            .rgba
            .chunks_exact(4)
            .filter(|pixel| *pixel == [255, 255, 255, 255])
            .count()
    }

    #[test]
    fn a_title_is_written_on_a_band_in_the_lower_part() {
        let mut frame = Frame::filled(320, 180, [200, 40, 40, 255]);
        write(&mut frame, "Hi", None);
        // Letters two pixels to the font's one: H lights 17 cells, I 11.
        assert_eq!(white(&frame), (17 + 11) * 4);
        // The top of the picture is untouched; the band is darker red.
        assert_eq!(frame.pixel(10, 10), [200, 40, 40, 255]);
        let band = frame.pixel(10, 160);
        assert!(band[0] < 100 && band[3] == 255, "{band:?}");
    }

    #[test]
    fn no_text_leaves_the_picture_as_it_was() {
        let mut frame = Frame::filled(64, 48, [1, 2, 3, 255]);
        let before = frame.clone();
        write(&mut frame, "   \n second line", None);
        assert_eq!(frame, before);
    }

    #[test]
    fn a_long_title_gets_smaller_letters_and_stays_inside() {
        assert_eq!(letter_size(Some(8), 1920, 1080, 10), 8);
        // Forty letters at size 8 would be 1920 wide: they take size 7.
        assert_eq!(letter_size(Some(8), 1920, 1080, 40), 7);
        assert_eq!(letter_size(None, 1920, 1080, 10), 12);
        assert_eq!(letter_size(None, 32, 32, 20), 1);
        let mut frame = Frame::filled(48, 32, [0, 0, 0, 255]);
        write(
            &mut frame,
            "A title far too long for a tiny picture",
            Some(4),
        );
        assert!(white(&frame) > 0);
    }

    #[test]
    fn other_alphabets_and_unknown_letters_have_a_place() {
        assert_eq!(glyph('Ж'), [0x15, 0x15, 0x0E, 0x04, 0x0E, 0x15, 0x15]);
        assert_eq!(
            letters("привет, мир"),
            "ПРИВЕТ, МИР".chars().collect::<Vec<_>>()
        );
        assert_eq!(glyph('漢'), BOX);
        assert_eq!(saved_size(&Json::object().with("letter", 99)), Some(32));
        assert_eq!(saved_size(&Json::Null), None);
    }
}
