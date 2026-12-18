//! The back and forward lists of the tabs on screen.
//!
//! A tab keeps its place in the order of opening for its whole life, so the lists hold
//! those places. A place of a closed tab stays in a list, and a move skips it.

use super::{Screen, Tab, Tabs};
use crate::app::App;
use crate::ui::text;

/// The most places in each list.
const MOST_VISITS: usize = 50;

#[derive(Default)]
pub(in crate::app) struct Visits {
    back: Vec<u64>,
    forward: Vec<u64>,
    /// The place of the tab on screen at the last check.
    seen: Option<u64>,
}

impl Tabs {
    /// Returns the place of the tab on screen in the order of opening.
    fn screen_place(&self) -> Option<u64> {
        let place = |tab| {
            self.opened_order()
                .into_iter()
                .find(|(_, item)| *item == tab)
        };
        let tab = match self.screen {
            Screen::Console => Tab::Console(self.active),
            Screen::Table(index) => Tab::Table(index),
            Screen::Diagram(index) => Tab::Diagram(index),
            Screen::Compare(index) => Tab::Compare(index),
            Screen::Transfer(index) => Tab::Transfer(index),
        };
        place(tab).map(|(opened, _)| opened)
    }
}

fn push(list: &mut Vec<u64>, place: u64) {
    if list.last() != Some(&place) {
        list.push(place);
    }
    if list.len() > MOST_VISITS {
        list.remove(0);
    }
}

impl App {
    /// Records a change of the tab on screen. A new change clears the forward list.
    pub(in crate::app) fn note_visit(&mut self) {
        let now = self.tabs.screen_place();
        let visits = &mut self.tabs.visits;
        if now == visits.seen {
            return;
        }
        if let Some(old) = visits.seen {
            push(&mut visits.back, old);
            visits.forward.clear();
        }
        visits.seen = now;
    }

    /// Shows the tab before the last change, or after it. A closed tab is skipped.
    pub(in crate::app) fn navigate(&mut self, forward: bool) {
        self.note_visit();
        let order = self.tab_order();
        let opened = self.tabs.opened_order();
        let position = |place: u64| {
            let tab = opened.iter().find(|(opened, _)| *opened == place)?.1;
            order.iter().position(|item| *item == tab)
        };
        let visits = &mut self.tabs.visits;
        let (from, to) = if forward {
            (&mut visits.forward, &mut visits.back)
        } else {
            (&mut visits.back, &mut visits.forward)
        };
        while let Some(place) = from.pop() {
            if Some(place) == visits.seen {
                continue;
            }
            let Some(index) = position(place) else {
                continue;
            };
            if let Some(seen) = visits.seen {
                push(to, seen);
            }
            visits.seen = Some(place);
            self.select_tab(index);
            return;
        }
        self.status = Some(
            if forward {
                text::NAVIGATE_NOTHING_FORWARD
            } else {
                text::NAVIGATE_NOTHING_BACK
            }
            .to_owned(),
        );
    }
}
