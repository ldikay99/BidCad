//! Letters to lines of text: a PDF only says where every letter stands.

use bidcad_geom::{Bounds2, Vec2};

use crate::ink::{Ink, Letter, Tint};

/// A gap of this much of an em between two letters is a space.
const SPACE: f64 = 0.18;
/// More than this much of an em is another text: the next column of a table.
const APART: f64 = 1.1;

/// Letters in a row that are one text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    /// Where its first letter stands.
    pub at: Vec2,
    /// Along the text and up, one point long.
    pub dir: Vec2,
    pub up: Vec2,
    /// Points, along the text.
    pub width: f64,
    /// Points: the size of the type and the height of its capitals.
    pub em: f64,
    pub capital: f64,
    pub font: u16,
    pub color: Tint,
    pub layer: u16,
    pub clip: u32,
    pub hidden: bool,
    /// Drawn twice to look bold.
    pub heavy: bool,
    /// Letters that the file does not name.
    pub unread: u32,
}

impl Line {
    pub fn end(&self) -> Vec2 {
        self.at + self.dir * self.width
    }
    pub fn middle(&self) -> Vec2 {
        self.at + self.dir * (self.width / 2.0) + self.up * (self.capital / 2.0)
    }
    pub fn bounds(&self) -> Bounds2 {
        let (down, top) = (self.up * (-0.2 * self.em), self.up * self.capital);
        Bounds2::from_points([self.at + down, self.end() + down, self.at + top, self.end() + top])
    }
    pub fn is_level(&self) -> bool {
        self.dir.x > 0.999
    }
    /// The same type, drawn the same way.
    fn alike(&self, o: &Line) -> bool {
        self.font == o.font
            && self.hidden == o.hidden
            && self.color == o.color
            && self.layer == o.layer
            && (self.em / o.em - 1.0).abs() < 0.03
            && self.dir.dot(o.dir) > 0.9998
            && self.up.dot(o.up) > 0.9998
    }
    /// How far `p` is from the end of the text, along it and across, in ems.
    fn gap(&self, p: Vec2) -> (f64, f64) {
        let d = p - self.end();
        (d.dot(self.dir) / self.em, d.dot(self.up) / self.em)
    }
    fn join(&mut self, o: &Line) {
        let gap = self.gap(o.at).0;
        if gap > SPACE && !self.text.ends_with(' ') && !o.text.starts_with(' ') {
            self.text.push(' ');
        }
        self.text.push_str(&o.text);
        self.width = (o.end() - self.at).dot(self.dir).max(self.width);
        self.unread += o.unread;
        self.heavy |= o.heavy;
    }
}

pub(crate) fn lines(ink: &Ink) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for l in &ink.letters {
        let Some(next) = alone(ink, l) else { continue };
        if let Some(last) = out.last_mut()
            && last.alike(&next)
        {
            let (along, across) = last.gap(next.at);
            if across.abs() < 0.1 {
                if last.text.ends_with(next.text.as_str()) && (along * last.em + next.width).abs() < 0.12 * last.em {
                    last.heavy = true;
                    continue;
                }
                if (-0.35..APART).contains(&along) {
                    last.join(&next);
                    continue;
                }
            }
        }
        out.push(next);
    }
    let mut out = gather(out);
    out.iter_mut().for_each(tidy);
    out.retain(|l| !l.text.is_empty() || l.unread > 0);
    out
}

fn alone(ink: &Ink, l: &Letter) -> Option<Line> {
    let em = l.up.len();
    if !(1e-3..1e5).contains(&em) {
        return None;
    }
    let up = l.up / em;
    // Sideways from up, on the side the text goes on to.
    let side = -up.perp();
    let dir = if l.step.dot(side) < 0.0 { -side } else { side };
    let width = l.step.dot(dir).clamp(0.0, 5.0 * em);
    let capital = ink.fonts.get(usize::from(l.font)).and_then(|f| f.capital).unwrap_or(0.716) * em;
    let unread = u32::from(l.text.is_empty() || l.text.contains(['\u{fffd}', '\0']));
    let text: String =
        l.text.chars().map(|c| if c.is_whitespace() || c == '\u{a0}' { ' ' } else { c }).filter(|c| !c.is_control() && *c != '\u{fffd}').collect();
    let (font, color, layer, clip, hidden) = (l.font, l.color, l.layer, l.clip, l.hidden);
    Some(Line { text, at: l.at, dir, up, width, em, capital, font, color, layer, clip, hidden, heavy: false, unread })
}

/// Joins pieces that were drawn at different times, and drops those drawn again on themselves.
fn gather(pieces: Vec<Line>) -> Vec<Line> {
    let turn = |l: &Line| (l.dir.angle().to_degrees() * 2.0).round() as i64;
    let high = |l: &Line| l.at.dot(l.up);
    let far = |l: &Line| l.at.dot(l.dir);
    let mut order: Vec<Line> = pieces;
    order.sort_by(|a, b| turn(a).cmp(&turn(b)).then(high(b).total_cmp(&high(a))).then(far(a).total_cmp(&far(b))));
    let mut out: Vec<Line> = Vec::with_capacity(order.len());
    let mut row: Vec<Line> = Vec::new();
    let mut close = |row: &mut Vec<Line>| {
        row.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let begin = out.len();
        for l in row.drain(..) {
            // Texts of another kind can lie between two pieces of one: look back a little.
            let known = out.get_mut(begin..).unwrap_or_default();
            let mate = known.iter_mut().rev().take(6).find_map(|m| {
                if !m.alike(&l) {
                    return None;
                }
                let (along, across) = m.gap(l.at);
                let again = m.at.dist(l.at) < 0.15 * m.em && m.text == l.text;
                (again || (across.abs() < 0.1 && (-0.35..APART).contains(&along))).then_some((m, again))
            });
            match mate {
                Some((m, true)) => m.heavy = true,
                Some((m, false)) => m.join(&l),
                None => out.push(l),
            }
        }
    };
    for l in order {
        if let Some(last) = row.last()
            && (turn(last) != turn(&l) || (high(last) - high(&l)).abs() > 0.12 * last.em.min(l.em))
        {
            close(&mut row);
        }
        row.push(l);
    }
    close(&mut row);
    out
}

/// No spaces at its ends, and one between words.
fn tidy(l: &mut Line) {
    let whole = l.text.chars().count();
    let front = l.text.chars().take_while(|c| *c == ' ').count();
    if front > 0 && whole > front {
        let skip = 0.27 * l.em * front as f64;
        l.at += l.dir * skip.min(l.width);
        l.width = (l.width - skip).max(0.0);
    }
    let back = l.text.chars().rev().take_while(|c| *c == ' ').count();
    if back > 0 && whole > back {
        l.width = (l.width - 0.27 * l.em * back as f64).max(0.0);
    }
    let words: Vec<&str> = l.text.split(' ').filter(|w| !w.is_empty()).collect();
    l.text = words.join(" ");
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ink::Font;

    /// Letters of `text`, half an em wide each, from `at` in the direction of `turn` degrees.
    pub(crate) fn write(ink: &mut Ink, text: &str, at: Vec2, em: f64, turn: f64) {
        if ink.fonts.is_empty() {
            ink.fonts.push(Font { name: "Sans".into(), capital: Some(0.7), ..Font::default() });
        }
        let dir = Vec2::from_angle(turn.to_radians());
        for (i, c) in text.chars().enumerate() {
            if c == ' ' {
                continue;
            }
            ink.letters.push(Letter {
                text: c.to_string().into(),
                at: at + dir * (i as f64 * em / 2.0),
                step: dir * (em / 2.0),
                up: dir.perp() * em,
                font: 0,
                color: [0; 3],
                layer: 0,
                hidden: false,
                clip: 0,
            });
        }
    }

    #[test]
    fn letters_become_lines_with_their_spaces() {
        let mut ink = Ink::default();
        write(&mut ink, "FLOOR PLAN", Vec2::new(10.0, 20.0), 12.0, 0.0);
        write(&mut ink, "12'-6\"", Vec2::new(50.0, 50.0), 8.0, 90.0);
        let l = lines(&ink);
        let texts: Vec<&str> = l.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["FLOOR PLAN", "12'-6\""]);
        let floor = l.first().unwrap();
        assert!(floor.at.near(Vec2::new(10.0, 20.0), 1e-9) && (floor.width - 60.0).abs() < 1e-9 && (floor.capital - 8.4).abs() < 1e-9);
        assert!(l.get(1).unwrap().dir.near(Vec2::Y, 1e-9));
    }

    #[test]
    fn a_table_keeps_its_columns_and_pieces_find_each_other() {
        let mut ink = Ink::default();
        // Two columns, drawn letter by letter in a wild order.
        write(&mut ink, "ROOM", Vec2::new(0.0, 0.0), 10.0, 0.0);
        write(&mut ink, "WINDOW", Vec2::new(100.0, 0.0), 10.0, 0.0);
        write(&mut ink, "W1", Vec2::new(100.0, -15.0), 10.0, 0.0);
        write(&mut ink, "Bed", Vec2::new(0.0, -15.0), 10.0, 0.0);
        write(&mut ink, "room", Vec2::new(15.0, -15.0), 10.0, 0.0);
        let texts: Vec<String> = lines(&ink).into_iter().map(|l| l.text).collect();
        assert_eq!(texts, ["ROOM", "WINDOW", "Bedroom", "W1"]);
    }

    #[test]
    fn what_is_drawn_twice_is_one_heavy_text() {
        let mut ink = Ink::default();
        write(&mut ink, "SECTION", Vec2::new(0.0, 0.0), 10.0, 0.0);
        write(&mut ink, "SECTION", Vec2::new(0.3, 0.0), 10.0, 0.0);
        let l = lines(&ink);
        assert_eq!(l.len(), 1);
        assert!(l.first().unwrap().heavy);
    }
}
