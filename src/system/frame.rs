//! The shape of a picture shown in a part of the screen, without the black a player or a game leaves around it.
use std::process::Command;

/// The lines of the bar around the picture may be in the shot: these pixels of each edge are not looked at.
const RIM: usize = 2;

/// How many lines are black at the start and at the end of each direction: top, bottom, left, right.
fn black(px: &[u8], w: usize, h: usize) -> Option<[usize; 4]> {
    let lit = |x: usize, y: usize| px[(y * w + x) * 3..][..3].iter().any(|&c| c > 8);
    if w < 40 || h < 40 {
        return None;
    }
    let (xs, ys) = (RIM..w - RIM, RIM..h - RIM);
    let row = |y: &usize| xs.clone().any(|x| lit(x, *y));
    let col = |x: &usize| ys.clone().any(|y| lit(*x, y));
    let (top, last) = (ys.clone().find(row)?, ys.clone().rev().find(row)?);
    let (left, right) = (xs.clone().find(col)?, xs.clone().rev().find(col)?);
    let real = |n: usize| if n <= RIM { 0 } else { n };
    Some([real(top), real(h - 1 - last), real(left), real(w - 1 - right)])
}

/// Width for a height of 1. Only when the black is on two opposite sides, as wide on both, and none on the others: a dark
/// scene or a title in the middle of the screen says nothing.
fn shape(edges: [usize; 4], w: usize, h: usize) -> Option<f64> {
    let [top, bottom, left, right] = edges;
    let even = |a: usize, b: usize, all: usize| a.abs_diff(b) <= 3 && a + b > 3 && (a + b) * 10 < all * 8;
    let none = |a: usize, b: usize| a + b <= 3;
    match (none(top, bottom), none(left, right)) {
        (false, true) if even(top, bottom, h) => Some(w as f64 / (h - top - bottom) as f64),
        (true, false) if even(left, right, w) => Some((w - left - right) as f64 / h as f64),
        _ => None,
    }
}

fn shot(area: &str) -> Option<(Vec<u8>, usize, usize)> {
    let out = Command::new("grim").args(["-t", "ppm", "-g", area, "-"]).output().ok()?.stdout;
    // "P6", width, height and 255, then the colours.
    let mut at = 0;
    let mut word = || {
        let from = at + out[at..].iter().position(|b| !b.is_ascii_whitespace())?;
        at = from + out[from..].iter().position(|b| b.is_ascii_whitespace())?;
        std::str::from_utf8(&out[from..at]).ok()
    };
    (word()? == "P6").then_some(())?;
    let (w, h) = (word()?.parse().ok()?, word()?.parse().ok()?);
    word()?;
    let px = out[at + 1..].to_vec();
    (w > 0 && h > 0 && px.len() >= w * h * 3).then_some((px, w, h))
}

/// AREA as "x,y WxH". Looks three times, and keeps what was black each time.
pub fn run(area: &str) -> Result<String, String> {
    let (mut least, mut size) = (None::<[usize; 4]>, (0, 0));
    for n in 0..3 {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
        let Some((px, w, h)) = shot(area) else { return Err("The screen could not be read.".into()) };
        if let Some(edges) = black(&px, w, h) {
            least = Some(least.map_or(edges, |l| std::array::from_fn(|i| l[i].min(edges[i]))));
            size = (w, h);
        }
    }
    Ok(least.and_then(|e| shape(e, size.0, size.1)).map_or(String::new(), |s| format!("{s:.4}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(w: usize, h: usize, x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> Option<f64> {
        let px: Vec<u8> = (0..w * h).flat_map(|i| [if x.contains(&(i % w)) && y.contains(&(i / w)) { 200 } else { 0 }; 3]).collect();
        shape(black(&px, w, h)?, w, h)
    }
    #[test]
    fn only_even_bars_on_two_sides_give_a_shape() {
        assert_eq!(picture(400, 300, 0..400, 50..250), Some(2.0));
        assert_eq!(picture(400, 300, 50..350, 0..300), Some(1.0));
        assert_eq!(picture(400, 300, 0..400, 0..300), None);
        assert_eq!(picture(400, 300, 150..250, 140..160), None);
        assert_eq!(picture(400, 300, 0..400, 200..300), None);
        assert_eq!(picture(400, 300, 0..0, 0..0), None);
        // The line of the bar at the right of the picture.
        let mut px: Vec<u8> = (0..400 * 300).flat_map(|i| [if (50..250).contains(&(i / 400)) { 200 } else { 0 }; 3]).collect();
        (0..300).for_each(|y| px[(y * 400 + 399) * 3] = 14);
        assert_eq!(shape(black(&px, 400, 300).unwrap(), 400, 300), Some(2.0));
    }
}
