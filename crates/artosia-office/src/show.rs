//! A deck played by the installed PowerPoint, with its animations, films and sound. One helper
//! process holds the show (`show.ps1`) for as long as it runs; orders go to it as lines and what
//! happens in the show comes back as lines.

use std::path::Path;
#[cfg(windows)]
use std::process::ChildStdin;

use crate::error::Error;

/// What the show is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The next step: an animation of the slide, or the slide after it.
    Next,
    Previous,
    /// A slide by its number in the file.
    GoTo(usize),
    Black(bool),
    End,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Order {
    fn line(self) -> String {
        match self {
            Order::Next => "next\n".into(),
            Order::Previous => "previous\n".into(),
            Order::GoTo(number) => format!("goto {number}\n"),
            Order::Black(on) => format!("black {}\n", u8::from(on)),
            Order::End => "end\n".into(),
        }
    }
}

/// What the show says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The deck is open in the PowerPoint of this process number, and its window is about to come.
    Starting(u32),
    /// The window is there and takes orders.
    Ready,
    /// The slide on show now, by its number in the file.
    At(usize),
    /// Next was asked for on the last step of the last slide.
    PastEnd,
    /// Previous was asked for on the first step of the first slide.
    PastStart,
    /// PowerPoint is not on this computer.
    Missing,
    /// PowerPoint could not open or show the deck.
    Failed,
    /// The show is over, whoever ended it. Always the last.
    Ended,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn heard(line: &str) -> Option<Heard> {
    let mut words = line.split_whitespace();
    Some(match (words.next()?, words.next()) {
        ("starting", Some(id)) => Heard::Starting(id.parse().ok()?),
        ("ready", _) => Heard::Ready,
        ("at", Some(number)) => Heard::At(number.parse().ok()?),
        ("past", Some("end")) => Heard::PastEnd,
        ("past", Some("start")) => Heard::PastStart,
        ("failed", Some("missing")) => Heard::Missing,
        ("failed", _) => Heard::Failed,
        ("ended", _) => Heard::Ended,
        _ => return None,
    })
}

/// A show that is running or starting. Letting go of it ends the show.
pub struct Show {
    #[cfg(windows)]
    orders: ChildStdin,
}

#[cfg(windows)]
impl Show {
    /// Starts showing `deck` at the slide `from`, full screen or in a window. `say` is called with
    /// each thing heard, from a thread of its own.
    pub fn start(deck: &Path, from: usize, full_screen: bool, say: impl Fn(Heard) + Send + 'static) -> Result<Show, Error> {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;
        let mut cmd = crate::export::powershell(include_str!("show.ps1"));
        cmd.env("ARTOSIA_PPTX", std::path::absolute(deck)?).env("ARTOSIA_START", from.to_string()).env("ARTOSIA_SHOW_TYPE", if full_screen { "1" } else { "2" });
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(orders), Some(answers)) = (child.stdin.take(), child.stdout.take()) else { return Err(Error::Export("the helper has no pipes".into())) };
        std::thread::spawn(move || {
            for line in BufReader::new(answers).lines().map_while(Result::ok) {
                if let Some(news) = heard(&line).filter(|news| *news != Heard::Ended) {
                    say(news);
                }
            }
            // The pipe closes when the helper is gone, also when it was killed and said nothing.
            let _ = child.wait();
            say(Heard::Ended);
        });
        Ok(Show { orders })
    }

    /// Passes an order on; one to a show that has just ended is lost, and `Heard::Ended` says so.
    pub fn tell(&mut self, order: Order) {
        use std::io::Write;
        let _ = self.orders.write_all(order.line().as_bytes()).and_then(|()| self.orders.flush());
    }
}

#[cfg(not(windows))]
impl Show {
    pub fn start(_deck: &Path, _from: usize, _full_screen: bool, _say: impl Fn(Heard) + Send + 'static) -> Result<Show, Error> {
        Err(Error::NoRenderer)
    }

    pub fn tell(&mut self, _order: Order) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_of_the_helper_is_one_thing_heard() {
        let lines = ["starting 4120", "ready", "at 12", "past end", "past start", "failed missing", "failed open", "ended"];
        let want = [Heard::Starting(4120), Heard::Ready, Heard::At(12), Heard::PastEnd, Heard::PastStart, Heard::Missing, Heard::Failed, Heard::Ended];
        assert_eq!(lines.map(|line| heard(line).unwrap()), want);
        assert_eq!((heard(""), heard("at x"), heard("something else")), (None, None, None));
        assert_eq!([Order::GoTo(7), Order::Black(true), Order::End].map(Order::line), ["goto 7\n", "black 1\n", "end\n"]);
    }

    /// Plays the deck named by `ARTOSIA_DECK` (five slides, the fourth hidden, the second with two
    /// animations) in a window through the real PowerPoint.
    #[test]
    #[ignore = "starts PowerPoint"]
    #[cfg(windows)]
    fn a_show_steps_through_animations_and_slides_and_says_where_it_is() {
        let deck = std::env::var_os("ARTOSIA_DECK").expect("ARTOSIA_DECK names the deck");
        let (tx, rx) = std::sync::mpsc::channel();
        let mut show = Show::start(Path::new(&deck), 1, false, move |news| tx.send(news).unwrap_or(())).unwrap();
        let next = || rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        assert!(matches!(next(), Heard::Starting(id) if id > 0));
        assert_eq!((next(), next()), (Heard::Ready, Heard::At(1)));
        show.tell(Order::Previous);
        assert_eq!(next(), Heard::PastStart);
        show.tell(Order::Next);
        assert_eq!(next(), Heard::At(2));
        // Two animations, then the next slide, then past the hidden one. At a person's pace: a press
        // while an animation runs only finishes it.
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(900));
            show.tell(Order::Next);
        }
        assert_eq!(next(), Heard::At(3));
        show.tell(Order::Next);
        assert_eq!(next(), Heard::At(5));
        show.tell(Order::Next);
        assert_eq!(next(), Heard::PastEnd);
        show.tell(Order::GoTo(2));
        assert_eq!(next(), Heard::At(2));
        drop(show);
        assert_eq!(next(), Heard::Ended, "letting go of the show ends it");
    }
}
