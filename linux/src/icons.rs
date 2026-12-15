//! The icons. Windows has a font for them that only Windows may use, so these are drawn here.
//! Their numbers are the ones of that font, so the code that shows them is the same in both versions.

use tiny_skia::{Path, PathBuilder};

/// How many units wide and high an icon is. Lines are one unit wide, so at 16 pixels they are sharp.
pub const GRID: f32 = 16.0;

/// The shapes of an icon. Those with a number are lines of that width, the others are filled.
pub fn paths(glyph: char) -> Vec<(Path, Option<f32>)> {
    let lines: Vec<Option<Path>> = match glyph {
        // A moon.
        '\u{E708}' => vec![shape(|p| {
            arc(p, (8.0, 8.0), 7.5, -85.0, 148.0);
            p.cubic_to(6.6, 10.9, 9.7, 6.2, 8.6, 0.6);
            p.close();
        })],
        // Arrows down, up and to the right.
        '\u{E70D}' => vec![line(&[(2.5, 5.5), (8.0, 11.0), (13.5, 5.5)])],
        '\u{E70E}' => vec![line(&[(2.5, 10.5), (8.0, 5.0), (13.5, 10.5)])],
        '\u{E76C}' => vec![line(&[(5.5, 2.5), (11.0, 8.0), (5.5, 13.5)])],
        // Close.
        '\u{E711}' => vec![line(&[(2.5, 2.5), (12.5, 12.5)]), line(&[(12.5, 2.5), (2.5, 12.5)])],
        // A gear with six teeth.
        '\u{E713}' => vec![shape(gear), circle(8.0, 8.0, 2.5)],
        // A phone receiver.
        '\u{E717}' => vec![shape(|p| {
            p.move_to(5.2, 0.7);
            p.cubic_to(3.2, 1.3, 2.4, 2.7, 2.5, 4.5);
            p.cubic_to(2.7, 9.0, 5.9, 13.8, 9.6, 15.2);
            p.cubic_to(11.1, 15.7, 12.3, 15.2, 13.1, 14.1);
            p.cubic_to(13.6, 13.5, 13.6, 13.0, 13.2, 12.5);
            p.line_to(11.8, 10.7);
            p.cubic_to(11.4, 10.2, 10.9, 10.0, 10.3, 10.2);
            p.line_to(8.7, 10.7);
            p.cubic_to(7.4, 9.5, 6.5, 8.1, 6.1, 6.5);
            p.line_to(7.3, 5.2);
            p.cubic_to(7.8, 4.7, 7.9, 4.2, 7.7, 3.6);
            p.line_to(6.9, 1.5);
            p.cubic_to(6.6, 0.8, 6.0, 0.5, 5.2, 0.7);
            p.close();
        })],
        // A funnel.
        '\u{E71C}' => vec![shape(|p| {
            p.move_to(1.4, 1.5);
            p.line_to(14.6, 1.5);
            p.cubic_to(15.6, 1.5, 15.9, 2.5, 15.2, 3.1);
            p.line_to(10.1, 7.8);
            p.cubic_to(9.7, 8.2, 9.5, 8.6, 9.5, 9.1);
            p.line_to(9.5, 15.3);
            p.line_to(6.5, 13.4);
            p.line_to(6.5, 9.1);
            p.cubic_to(6.5, 8.6, 6.3, 8.2, 5.9, 7.8);
            p.line_to(0.8, 3.1);
            p.cubic_to(0.1, 2.5, 0.4, 1.5, 1.4, 1.5);
            p.close();
        })],
        // A list of apps.
        '\u{E71D}' => [1.5, 6.5, 11.5].into_iter().flat_map(|y| [rounded(1.5, y, 3.0, 3.0, 0.5), line(&[(6.5, y + 1.0), (14.5, y + 1.0)])]).collect(),
        // Loudspeakers, off and on.
        // Only in menus.
        '\u{E73E}' => vec![line(&[(2.0, 8.5), (6.0, 12.5), (14.0, 3.5)])],
        '\u{E74F}' => vec![shape(speaker), line(&[(9.5, 5.5), (14.5, 10.5)]), line(&[(14.5, 5.5), (9.5, 10.5)])],
        '\u{E767}' => {
            let wave = |radius: f32, half: f32| shape(|p| arc(p, (6.5, 8.0), radius, -half, half));
            vec![shape(speaker), wave(3.2, 51.0), wave(6.0, 48.6), wave(8.9, 44.2)]
        }
        // Play.
        '\u{E768}' => vec![shape(|p| {
            p.move_to(2.5, 2.6);
            p.cubic_to(2.5, 1.5, 3.4, 1.1, 4.2, 1.6);
            p.line_to(13.9, 7.1);
            p.cubic_to(14.6, 7.5, 14.6, 8.5, 13.9, 8.9);
            p.line_to(4.2, 14.4);
            p.cubic_to(3.4, 14.9, 2.5, 14.5, 2.5, 13.4);
            p.close();
        })],
        // Put the receiver down.
        '\u{E778}' => {
            let receiver = shape(|p| {
                p.move_to(1.7, 6.1);
                p.cubic_to(1.7, 3.9, 5.5, 2.6, 8.5, 2.6);
                p.cubic_to(11.6, 2.6, 15.4, 3.9, 15.4, 6.1);
                p.line_to(15.4, 7.3);
                p.cubic_to(15.4, 8.0, 14.9, 8.3, 14.3, 8.3);
                p.line_to(12.6, 8.3);
                p.cubic_to(12.0, 8.3, 11.5, 8.0, 11.4, 7.4);
                p.line_to(11.1, 5.9);
                p.cubic_to(9.5, 5.2, 7.6, 5.2, 6.0, 5.9);
                p.line_to(5.7, 7.4);
                p.cubic_to(5.6, 8.0, 5.1, 8.3, 4.5, 8.3);
                p.line_to(2.8, 8.3);
                p.cubic_to(2.2, 8.3, 1.7, 8.0, 1.7, 7.3);
                p.close();
            });
            vec![receiver, line(&[(8.5, 8.5), (8.5, 13.4)]), line(&[(6.5, 11.5), (8.5, 13.5), (10.5, 11.5)])]
        }
        // A painter's palette.
        '\u{E790}' => vec![shape(|p| {
            p.move_to(7.8, 0.5);
            p.cubic_to(12.2, 0.5, 15.5, 3.8, 15.5, 8.2);
            p.cubic_to(15.5, 12.6, 13.2, 15.5, 10.6, 15.5);
            p.cubic_to(8.4, 15.5, 7.4, 14.0, 7.3, 12.0);
            p.cubic_to(7.2, 10.2, 6.7, 9.3, 5.5, 9.2);
            p.cubic_to(4.3, 9.1, 3.7, 10.1, 2.7, 10.0);
            p.cubic_to(1.3, 9.9, 0.5, 8.7, 0.6, 7.2);
            p.cubic_to(0.9, 3.2, 3.9, 0.5, 7.8, 0.5);
            p.close();
        })],
        // A screen.
        '\u{E7F4}' => vec![rounded(0.5, 0.5, 15.0, 12.0, 1.4), line(&[(5.5, 12.5), (5.5, 15.5)]), line(&[(10.5, 12.5), (10.5, 15.5)]), line(&[(3.5, 15.5), (12.5, 15.5)])],
        // A house.
        '\u{E80F}' => vec![shape(|p| {
            p.move_to(1.5, 7.2);
            p.cubic_to(1.5, 6.7, 1.7, 6.3, 2.0, 6.0);
            p.line_to(7.2, 0.9);
            p.cubic_to(7.7, 0.4, 8.3, 0.4, 8.8, 0.9);
            p.line_to(14.0, 6.0);
            p.cubic_to(14.3, 6.3, 14.5, 6.7, 14.5, 7.2);
            p.line_to(14.5, 13.4);
            p.cubic_to(14.5, 14.1, 14.1, 14.5, 13.4, 14.5);
            p.line_to(10.5, 14.5);
            p.cubic_to(9.8, 14.5, 9.5, 14.2, 9.5, 13.5);
            p.line_to(9.5, 10.2);
            p.cubic_to(9.5, 9.8, 9.3, 9.6, 8.9, 9.6);
            p.line_to(7.1, 9.6);
            p.cubic_to(6.7, 9.6, 6.5, 9.8, 6.5, 10.2);
            p.line_to(6.5, 13.5);
            p.cubic_to(6.5, 14.2, 6.2, 14.5, 5.5, 14.5);
            p.line_to(2.6, 14.5);
            p.cubic_to(1.9, 14.5, 1.5, 14.1, 1.5, 13.4);
            p.close();
        })],
        // A clock that goes back.
        '\u{E81C}' => {
            vec![shape(|p| arc(p, (8.0, 8.0), 7.5, 180.0, -152.0)), line(&[(1.5, 0.6), (1.5, 4.5), (5.5, 4.5)]), line(&[(7.5, 3.5), (7.5, 8.5), (10.5, 8.5)])]
        }
        // A stack of layers.
        '\u{E81E}' => {
            let layer = |y: f32| {
                shape(|p| {
                    p.move_to(1.5, y);
                    p.line_to(7.4, y + 3.6);
                    p.quad_to(8.0, y + 4.0, 8.6, y + 3.6);
                    p.line_to(14.5, y);
                })
            };
            let top = shape(|p| {
                p.move_to(7.4, 1.7);
                p.quad_to(8.0, 1.3, 8.6, 1.7);
                p.line_to(14.1, 5.1);
                p.quad_to(14.8, 5.5, 14.1, 5.9);
                p.line_to(8.6, 9.3);
                p.quad_to(8.0, 9.7, 7.4, 9.3);
                p.line_to(1.9, 5.9);
                p.quad_to(1.2, 5.5, 1.9, 5.1);
                p.close();
            });
            vec![top, layer(8.3), layer(10.8)]
        }
        // Two arrows in a circle.
        '\u{E895}' => vec![
            shape(|p| arc(p, (8.0, 8.0), 7.4, 199.5, 340.5)),
            line(&[(15.4, 1.6), (15.4, 5.5), (11.5, 5.5)]),
            shape(|p| arc(p, (8.0, 8.0), 7.4, 19.5, 160.5)),
            line(&[(0.6, 14.4), (0.6, 10.5), (4.5, 10.5)]),
        ],
        // A speech bubble.
        '\u{E8BD}' => {
            let bubble = shape(|p| {
                arc(p, (8.0, 8.0), 7.5, 112.0, -206.0);
                p.line_to(0.6, 15.4);
                p.close();
            });
            vec![bubble, line(&[(5.5, 6.5), (10.5, 6.5)]), line(&[(5.5, 9.5), (8.5, 9.5)])]
        }
        _ => vec![],
    };
    let mut paths: Vec<(Path, Option<f32>)> = lines.into_iter().flatten().map(|path| (path, Some(1.0))).collect();
    if glyph == '\u{E790}' {
        let dots = [(7.7, 3.7), (10.8, 4.7), (12.5, 7.0), (12.5, 10.0), (10.5, 12.0)];
        paths.extend(dots.iter().filter_map(|(x, y)| Some((circle(*x, *y, 0.75)?, None))));
    }
    paths
}

fn shape(draw: impl FnOnce(&mut PathBuilder)) -> Option<Path> {
    let mut path = PathBuilder::new();
    draw(&mut path);
    path.finish()
}

fn line(points: &[(f32, f32)]) -> Option<Path> {
    shape(|p| {
        p.move_to(points[0].0, points[0].1);
        points[1..].iter().for_each(|(x, y)| p.line_to(*x, *y));
    })
}

fn circle(x: f32, y: f32, radius: f32) -> Option<Path> {
    PathBuilder::from_circle(x, y, radius)
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    shape(|p| {
        p.move_to(x + r, y);
        p.line_to(x + w - r, y);
        p.quad_to(x + w, y, x + w, y + r);
        p.line_to(x + w, y + h - r);
        p.quad_to(x + w, y + h, x + w - r, y + h);
        p.line_to(x + r, y + h);
        p.quad_to(x, y + h, x, y + h - r);
        p.line_to(x, y + r);
        p.quad_to(x, y, x + r, y);
        p.close();
    })
}

/// A part of a circle. Degrees go clockwise, 0 is on the right.
fn arc(path: &mut PathBuilder, (x, y): (f32, f32), radius: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 45.0).ceil().max(1.0);
    let step = ((to - from) / steps).to_radians();
    // How long the handles of each part have to be.
    let handle = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    let mut angle = from.to_radians();
    let at = |angle: f32| (x + radius * angle.cos(), y + radius * angle.sin());
    let (start_x, start_y) = at(angle);
    path.move_to(start_x, start_y);
    for _ in 0..steps as u32 {
        let next = angle + step;
        let ((ax, ay), (bx, by)) = (at(angle), at(next));
        path.cubic_to(ax - handle * angle.sin(), ay + handle * angle.cos(), bx + handle * next.sin(), by - handle * next.cos(), bx, by);
        angle = next;
    }
}

fn speaker(path: &mut PathBuilder) {
    path.move_to(6.4, 3.0);
    path.line_to(3.7, 5.5);
    path.line_to(1.9, 5.5);
    path.cubic_to(1.0, 5.5, 0.5, 6.0, 0.5, 6.9);
    path.line_to(0.5, 9.1);
    path.cubic_to(0.5, 10.0, 1.0, 10.5, 1.9, 10.5);
    path.line_to(3.7, 10.5);
    path.line_to(6.4, 13.0);
    path.close();
}

fn gear(path: &mut PathBuilder) {
    let at = |degrees: f32, radius: f32| (8.0 + radius * degrees.to_radians().cos(), 8.0 + radius * degrees.to_radians().sin());
    for tooth in 0..6 {
        let middle = tooth as f32 * 60.0 - 90.0;
        let points = [at(middle - 11.0, 7.5), at(middle + 11.0, 7.5), at(middle + 17.0, 5.7)];
        for (i, (x, y)) in points.into_iter().enumerate() {
            if tooth == 0 && i == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
        }
        // Between two teeth it curves towards the middle.
        let ((cx, cy), (x, y)) = (at(middle + 30.0, 4.6), at(middle + 43.0, 5.7));
        path.quad_to(cx, cy, x, y);
    }
    path.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_stay_in_their_box() {
        let used = "\u{E708}\u{E70D}\u{E70E}\u{E711}\u{E713}\u{E717}\u{E71C}\u{E71D}\u{E74F}\u{E767}\u{E768}\u{E76C}\u{E778}\u{E790}\u{E7F4}\u{E80F}\u{E81C}\u{E81E}\u{E895}\u{E8BD}";
        for glyph in used.chars() {
            let paths = paths(glyph);
            assert!(!paths.is_empty());
            for (path, width) in paths {
                let (bounds, half) = (path.compute_tight_bounds().unwrap(), width.unwrap_or(0.0) / 2.0);
                let inside = bounds.left() - half > -0.2 && bounds.top() - half > -0.2 && bounds.right() + half < GRID + 0.2 && bounds.bottom() + half < GRID + 0.2;
                assert!(inside, "{:X}: {bounds:?}", glyph as u32);
            }
        }
    }
}
